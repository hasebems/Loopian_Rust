//  Created by Hasebe Masahiko on 2026/01/26
//  Copyright (c) 2026 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use std::cell::RefCell;
use std::rc::Rc;

use super::elapse_loop_phr::*;
use super::note_translation::*;
use crate::common::lpnlib::*;
use crate::elapse::elapse_base::Elapse;
use crate::elapse::elapse_part::*;
use crate::elapse::meter_map::{AbsTick, MeterMap};
use crate::elapse::stack_elapse::ElapseStack;
use crate::elapse::tickgen::CrntTick;

/// のりしろ: instance の本体の前に置く tick 数。前にずれる音（装飾音符、アルペジオ、散らし）を置く場所
pub const LOOP_MARGIN: i32 = 480;

//*******************************************************************
//          Phrase Stock
//*******************************************************************
/// のりしろを足したフレーズと、データの頭から本体の開始までの tick 数（lead）
struct PhrStock {
    phr: PhrData,
    /// lead: 本体の開始より前に、instance を始める tick 数。
    /// = のりしろ（LOOP_MARGIN = 480）+ 弱起の長さ。データの tick 0 は、本体の開始の lead 前にあたる。
    /// 4/4 なら、弱起なし 480、`A4:` 960、`A3:` 1440、`A2:` 1920（弱起の拍の制限で、1 小節を超えない）。
    /// 使うところ:
    /// - instance の開始（origin）= 本体の開始 − lead（`PhrLoopWrapper::new`）
    /// - 次のループ・小節指定・Variation を決めて instance を作る時点 = その本体の開始 − lead
    ///   （`loop_decision`, `reserved_decision`）
    /// - 再生開始ののりしろ = 全パートの lead の最大（`start_lead` → `ElapseStack::start`）
    lead: i32,
}
impl PhrStock {
    fn empty() -> Self {
        Self {
            phr: PhrData::empty(),
            lead: 0,
        }
    }
    /// 本体の長さ（鳴り終わるまで）。次にどこから始めるかは、次に鳴らすフレーズの nobar で決まる
    fn period(&self) -> i32 {
        self.phr.whole_tick as i32 - self.lead
    }
    /// 空のフレーズ（小節の予定の `[]`）。鳴っているフレーズを終わらせるのを、少し前に決める
    fn empty_at_msr(phr: PhrData) -> Self {
        Self {
            phr,
            lead: LOOP_MARGIN,
        }
    }
    fn is_empty(&self) -> bool {
        self.phr.whole_tick == 0
    }
    /// 始まってから elapsed tick 経った時点の、ループの頭からの tick。もう鳴り終わっていれば None
    /// 次の周の始まりは、フレーズを読んだ拍子で数える
    fn tick_in_loop(&self, elapsed: i32) -> Option<i32> {
        let period = self.period();
        if period <= 0 {
            return None;
        }
        let msr = (self.phr.msr_tick as i32).max(1);
        let step = if self.phr.nobar {
            period
        } else {
            (period + msr - 1) / msr * msr
        };
        if self.phr.do_loop {
            Some(elapsed % step)
        } else {
            (elapsed < period).then_some(elapsed)
        }
    }
    /// 前にのりしろを足す。後ろには足さない（古い instance は本体の終わりで終わる）
    /// 弱起は、cmd が弱起の拍の前に入れた休符を読み飛ばし、弱起の開始の LOOP_MARGIN 前をデータの頭にする。
    /// 弱起の小節の長さは、cmd がフレーズを読んだ拍子（msg.msr_tick）で数える
    fn with_margin(mut msg: PhrData) -> Self {
        if msg.whole_tick == 0 {
            return Self { phr: msg, lead: 0 };
        }
        let (shift, lead) = if msg.auftakt == 0 {
            (LOOP_MARGIN, LOOP_MARGIN)
        } else {
            // 休符は 4 分音符なので拍子の分母によらない
            let auftakt_start = (msg.auftakt as i32 - 1) * DEFAULT_TICK_FOR_QUARTER;
            let auftakt_len = msg.msr_tick as i32 - auftakt_start;
            (LOOP_MARGIN - auftakt_start, LOOP_MARGIN + auftakt_len)
        };
        msg.whole_tick += shift as i16;
        msg.evts.iter_mut().for_each(|evt| {
            evt.set_tick(evt.tick() + shift as i16);
        });
        msg.evts.retain(|evt| evt.tick() >= 0);
        msg.ana.iter_mut().for_each(|ana| {
            ana.set_tick(ana.tick() + shift as i16);
        });
        msg.ana
            .retain(|ana| !matches!(ana, AnaEvt::Beat(b) if b.tick < 0));
        Self { phr: msg, lead }
    }
}

//*******************************************************************
//          Phrase Loop Wrapper Struct
//*******************************************************************
#[derive(Clone)]
struct PhrLoopWrapper {
    origin: AbsTick,      // instance の開始（データの tick 0）
    body_start: AbsTick,  // 本体の開始（Msr は小節頭。NoBar は小節頭とは限らない）
    body_end: AbsTick,    // 本体の終わり（鳴り終わる点）
    end_msr_top: AbsTick, // body_end かそれより後の最初の小節頭
    body_msr: i32,        // 本体の最初の小節番号（表示用）
    loop_msrs: i32,       // 本体の小節数（表示用。NoBar は 0）
    whole_tick: i32,
    do_loop: bool, // 鳴り終わったあと、自分に戻るか
    nobar: bool,   // 前が鳴り終わった直後から始まれるか（表示の数え方にも使う）
    decided: bool, // 次のループで何を鳴らすかを決めた
    phrase: Rc<RefCell<PhraseLoop>>,
    head_ties: Vec<HeadTie>,
    /// 先頭にタイがあるとき、そのタイで音を伸ばした、前のフレーズ
    tie_src: Option<Rc<RefCell<PhraseLoop>>>,
}
impl PhrLoopWrapper {
    fn new(
        body_start: AbsTick,
        pbp: PartBasicPrm,
        loop_id: u32,
        turnnote: i16,
        inst_part: InstPart,
        (stock, evts): (&PhrStock, Vec<PhrEvt>), // evts: stock.phr.evts に Beat Filter をかけたもの
        mm: &MeterMap,
    ) -> Self {
        let origin = body_start + (-stock.lead);
        let period = stock.period().max(0);
        let body_msr = mm.to_msr_tick(body_start).0;
        let body_end = body_start + period;
        let end_msr_top = mm.ceil_msr_top(body_end);
        let loop_msrs = if stock.phr.nobar {
            0
        } else {
            // 自分に戻るときは、鳴り終わったあとの最初の小節頭から。そこまでの休みも含めて数える
            mm.to_msr_tick(end_msr_top).0 - body_msr
        };
        #[cfg(feature = "verbose")]
        println!(
            "**** PhrLoopWrapper::new: loop_id: {}, origin: {:?}, period: {}",
            loop_id, origin, period
        );
        let phrase = PhraseLoop::new(
            loop_id,
            pbp.part_num,
            PhraseLoopParam::new(
                pbp.keynote,
                origin,
                evts,
                stock.phr.ana.to_vec(),
                stock.phr.whole_tick as i32,
                turnnote,
                inst_part,
            ),
        );
        Self {
            origin,
            body_start,
            body_end,
            end_msr_top,
            body_msr,
            loop_msrs,
            whole_tick: stock.phr.whole_tick as i32,
            do_loop: stock.phr.do_loop,
            nobar: stock.phr.nobar,
            decided: period == 0, // 周期のないものは繰り返さない
            phrase,
            head_ties: stock.phr.head_ties.clone(),
            tie_src: None,
        }
    }
    /// join から始まるフレーズのタイがつながる相手。
    /// それまでに自分の音がなければ（先頭のタイが続いていれば）、自分がつながった相手
    fn tie_target(&self, join: AbsTick) -> &Rc<RefCell<PhraseLoop>> {
        match &self.tie_src {
            Some(src) if !self.phrase.borrow().has_evt_before(join) => src,
            _ => &self.phrase,
        }
    }
    fn set_destroy(&self) {
        // PhraseLoop の destroy をセット
        self.phrase.borrow_mut().set_destroy();
    }
    /// 本体を再生中か
    fn is_crnt(&self, crnt_: &CrntTick) -> bool {
        self.body_start <= crnt_.tick && crnt_.tick < self.body_end
    }
}

//*******************************************************************
//          Phrase Loop Manager Struct
//*******************************************************************
pub struct PhrLoopManager {
    loop_id: u32,             // loop sid
    phr_stock: Vec<PhrStock>, // 0: Normal
    phr_idx: usize,           // 0: Normal, 現在再生されている phr_stock の index
    inst_part: InstPart,
    phr_instance_a: Option<PhrLoopWrapper>,
    phr_instance_b: Option<PhrLoopWrapper>,
    a_is_gened_last: bool, // true: instance_a, false: instance_b
    begin_phr_ev: bool,
    reserved_start: Option<(AbsTick, PhraseAs)>, // 小節指定・Variation の開始の予約（本体の開始, 使う Phrase）
    new_phrase: bool,                            // 新しい Phrase に、次のループから切り替える
    msr_start: Option<(AbsTick, PhrStock)>,      // 小節の予定から送られた Normal と、その本体の開始
    del_at: Option<AbsTick>,                     // この時点で両方の instance を削除する
    turnnote: i16,
    keynote_stock: Option<u8>, // 0-11
}
impl PhrLoopManager {
    /// 一度の判断で作る instance の数の上限（周期がのりしろより短いときに、先の分まで作り続けないため）
    const MAX_GEN_AT_ONCE: usize = 8;

    pub fn new(inst_part: InstPart) -> Self {
        Self {
            loop_id: 0,
            phr_stock: vec![PhrStock::empty()],
            phr_idx: 0,
            inst_part,
            phr_instance_a: None,
            phr_instance_b: None,
            a_is_gened_last: false,
            begin_phr_ev: false,
            reserved_start: None,
            new_phrase: false,
            msr_start: None,
            del_at: None,
            turnnote: DEFAULT_TURNNOTE,
            keynote_stock: None, // 0-11
        }
    }
    /// 小節頭の処理。body_next: 次の小節頭（そこから本体を始める instance を予約する）
    pub fn msrtop(
        &mut self,
        crnt_: &CrntTick,
        estk: &mut ElapseStack,
        pbp: PartBasicPrm,
        vari_num: usize,
        body_next: AbsTick,
    ) {
        if let Some(at) = self.del_at
            && at <= crnt_.tick
        {
            self.del_a();
            self.del_b();
            self.del_at = None;
        }

        // 次の小節頭から始める Phrase（小節指定、Variation）を予約する
        let next_msr = estk.tg().meter_map().to_msr_tick(body_next).0;
        let msr_phr = PhraseAs::Measure(next_msr as usize);
        let vari_phr = PhraseAs::Variation(vari_num);
        if self.exists_same_vari(&msr_phr).is_some() {
            self.reserved_start = Some((body_next, msr_phr));
        } else if vari_num != 0 && self.exists_same_vari(&vari_phr).is_some() {
            self.reserved_start = Some((body_next, vari_phr));
        }
        let reserved_next = matches!(self.reserved_start, Some((t, _)) if t == body_next);

        if self.begin_phr_ev {
            // start 直後: 次の小節頭から本体を始める
            self.begin_phr_ev = false;
            if !reserved_next {
                self.phr_idx = 0;
                self.start_from_stock(body_next, estk, pbp);
            }
        }

        // key が変更されている場合
        if let Some(knt) = self.keynote_stock {
            self.change_newkey(knt);
            self.keynote_stock = None; // 予約をリセット
        }
    }
    /// 判断の時点に達したものを処理する
    pub fn decide(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack, pbp: PartBasicPrm) {
        for _ in 0..Self::MAX_GEN_AT_ONCE {
            // 小節の予定から送られた Normal
            if let Some((body, stock)) = &self.msr_start
                && *body + (-stock.lead) <= crnt_.tick
            {
                self.begin_msr_start(None, estk, pbp);
                continue;
            }
            // 小節指定・Variation の開始
            if let Some((body, vari)) = self.reserved_start.clone()
                && self.reserved_decision(body, &vari) <= crnt_.tick
            {
                self.reserved_start = None;
                if let Some(idx) = self.exists_same_vari(&vari) {
                    self.phr_idx = idx;
                    self.gen_instance(body, estk, pbp);
                }
                continue;
            }
            // 次のループ
            if let Some(dcs) = self.loop_decision()
                && dcs <= crnt_.tick
            {
                let Some(w) = self.crnt_phr() else { break };
                let (body, do_loop) = (self.next_body(w), w.do_loop);
                if let Some(msr_body) = self.msr_start.as_ref().map(|(b, _)| *b)
                    && msr_body <= body
                {
                    if self.phr_idx != 0 && msr_body < body {
                        // 小節の予定の時点をまたいで Variation が鳴る。中身だけを入れ替えて、決め直す
                        self.begin_msr_start(None, estk, pbp);
                    } else if let Some(w) = self.last_gen_mut() {
                        // 次は、小節の予定のフレーズから始まる
                        w.decided = true;
                    }
                    continue;
                }
                if let Some(w) = self.last_gen_mut() {
                    w.decided = true;
                }
                if self.phr_idx != 0 {
                    // Variation の終わり
                    self.phr_idx = 0; // 0: Normal
                    self.new_phrase = false;
                    self.gen_instance(body, estk, pbp);
                } else if self.new_phrase {
                    // new_phrase の場合
                    self.new_phrase = false;
                    self.gen_instance(body, estk, pbp);
                } else if do_loop {
                    // Loop 指定の場合
                    self.gen_instance(body, estk, pbp);
                }
                continue;
            }
            break;
        }
    }
    /// 次に判断する時点
    pub fn next_decision(&self) -> Option<AbsTick> {
        let rsv = self
            .reserved_start
            .as_ref()
            .map(|(body, vari)| self.reserved_decision(*body, vari));
        let msr = self
            .msr_start
            .as_ref()
            .map(|(body, stock)| *body + (-stock.lead));
        [rsv, msr, self.loop_decision()].into_iter().flatten().min()
    }
    pub fn start(&mut self) {
        self.phr_idx = 0; // 0: Normal
        self.del_a();
        self.del_b();
        self.reserved_start = None;
        self.new_phrase = false;
        self.msr_start = None;
        self.del_at = None;
        if self.phr_stock[0].phr.whole_tick != 0 {
            self.begin_phr_ev = true;
        }
    }
    pub fn sync(&mut self, crnt_: &CrntTick, estk_: &mut ElapseStack, pbp: PartBasicPrm) {
        self.phr_idx = 0; // 0: Normal
        self.new_phrase = false;
        let body = estk_.tg().meter_map().next_msr_top(crnt_.tick);
        if self.msr_start.as_ref().is_some_and(|(b, _)| *b == body) {
            return; // その小節頭から、小節の予定のフレーズが始まる
        }
        self.gen_instance(body, estk_, pbp);
    }
    pub fn stop(&mut self) {
        self.reserved_start = None;
        self.msr_start = None;
    }
    /// 拍子変更を予約したあとにコールされる。鳴り終わったあとの最初の小節頭を、新しい小節線で数え直す。
    /// すでに作った次のループの instance が、まだ本体を始めておらず、本体の開始が新しい小節線で小節の途中になるときは、
    /// 次の小節頭（1 小節より短い分だけ後ろ）から本体を始めるように作り直す（nobar() でないフレーズは小節頭から始まるため）。
    /// これが起きるのは、lead（のりしろ + 弱起）が今の 1 小節より長いときだけ。
    /// 弱起がもう鳴り始めていれば、鳴った音はそのままにして、まだ鳴っていない音から続ける（追いかけ再生と同じ）。
    /// 残りの弱起の音は、ずらした分だけ遅れて鳴る
    pub fn meter_reserved(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack, pbp: PartBasicPrm) {
        let mm = estk.tg().meter_map();
        for w in [self.phr_instance_a.as_mut(), self.phr_instance_b.as_mut()]
            .into_iter()
            .flatten()
        {
            w.end_msr_top = mm.ceil_msr_top(w.body_end);
            if !w.nobar {
                w.loop_msrs = mm.to_msr_tick(w.end_msr_top).0 - w.body_msr;
            }
        }
        let Some(w) = self.crnt_phr() else {
            return;
        };
        let new_body = mm.ceil_msr_top(w.body_start);
        if w.nobar || crnt_.tick >= w.body_start || new_body == w.body_start {
            return;
        }
        // まだ鳴っていない最初のイベントの、データの頭からの tick
        let resume = w.phrase.borrow().next_tick_in_phrase();
        self.cancel_ties(w.body_start);
        // 古い instance は消す（すでに鳴っている音はそのまま鳴る）
        if self.a_is_gened_last {
            self.del_a();
        } else {
            self.del_b();
        }
        self.gen_instance(new_body, estk, pbp);
        if let Some(nw) = self.last_gen_mut() {
            nw.phrase.borrow_mut().set_forward(resume);
        }
    }
    pub fn rcv_phrase(
        &mut self,
        msg: PhrData,
        crnt_: &CrntTick,
        estk_: &mut ElapseStack,
        pbp: PartBasicPrm,
        during_play: bool,
    ) {
        if msg.evts.is_empty() && msg.whole_tick == 0 {
            if !msg.ana.is_empty() {
                self.rcv_ana(msg.ana, crnt_);
            } else if let PhrStart::Msr(msr) = msg.start
                && during_play
            {
                let stock = PhrStock::empty_at_msr(msg);
                self.rcv_msr_start(msr, stock, crnt_.tick, estk_, pbp);
            } else if matches!(msg.start, PhrStart::Msr(_) | PhrStart::Past { .. }) {
                self.phr_stock[0] = PhrStock::empty();
            } else {
                // phrase = [] かつ ana = [] のときは、Phrase Loop を削除する
                self.empty_phrase(msg, crnt_, estk_);
            }
        } else {
            // Phrase 入力イベントがあった場合
            self.append_phrase(msg, crnt_, estk_, pbp, during_play);
        }
    }
    pub fn get_phr(&self) -> Option<&Rc<RefCell<PhraseLoop>>> {
        self.crnt_phr().map(|inst| &inst.phrase)
    }
    /// GUI で表示する Phrase Loop の小節数を返す（何小節目, 全何小節）
    /// NoBar のループは、ループの頭から経った tick で何小節目かを数え、全何小節は 0（出さない）
    pub fn gen_msrcnt(&self, crnt_: &CrntTick) -> Option<(i32, i32)> {
        let phrloop = self.loop_phr(crnt_)?;
        if phrloop.nobar {
            if phrloop.body_end <= phrloop.body_start {
                return None;
            }
            let elapsed = (crnt_.tick - phrloop.body_start).max(0);
            return Some((elapsed / crnt_.tick_for_onemsr.max(1) + 1, 0));
        }
        let denomirator = phrloop.loop_msrs;
        if denomirator == 0 {
            return None; // denominator が 0 の場合は None を返す
        }
        let numerator = crnt_.msr - phrloop.body_msr + 1;
        if numerator <= 0 {
            return Some((1, denomirator));
        }
        Some((numerator, denomirator))
    }
    pub fn del_phrase(&mut self) {
        self.del_a();
        self.del_b();
        self.phr_stock = vec![PhrStock::empty()];
        self.phr_idx = 0;
        self.reserved_start = None;
        self.new_phrase = false;
        self.msr_start = None;
        self.del_at = None;
        self.a_is_gened_last = true;
        self.begin_phr_ev = false;
    }
    pub fn set_turnnote(&mut self, tn: i16) {
        self.turnnote = tn;
    }
    pub fn whole_tick(&self) -> i32 {
        if let Some(phr) = self.crnt_phr() {
            phr.whole_tick
        } else {
            0
        }
    }
    /// 再生を始めるときに、鳴らし始める小節の頭より前に要る tick 数（このパートの lead の最大）
    /// 最初にどのフレーズ（Normal・小節指定・Variation）を鳴らすかは start のあとで決まるので、すべての最大をとる
    pub fn start_lead(&self) -> i32 {
        self.phr_stock
            .iter()
            .filter(|st| st.phr.whole_tick != 0)
            .map(|st| st.lead)
            .max()
            .unwrap_or(LOOP_MARGIN)
    }
    pub fn set_keynote_stock(&mut self, knt: u8) {
        self.keynote_stock = Some(knt);
    }
    //---------------------------------------------------------------
    fn change_newkey(&mut self, knt: u8) {
        // Phrase Loop の key を変更する
        if let Some(inst_a) = &self.phr_instance_a {
            inst_a.phrase.borrow_mut().set_keynote(knt);
        }
        if let Some(inst_b) = &self.phr_instance_b {
            inst_b.phrase.borrow_mut().set_keynote(knt);
        }
    }
    /// 最後に生成した instance
    fn crnt_phr(&self) -> Option<&PhrLoopWrapper> {
        if self.a_is_gened_last {
            self.phr_instance_a.as_ref()
        } else {
            self.phr_instance_b.as_ref()
        }
    }
    fn last_gen_mut(&mut self) -> Option<&mut PhrLoopWrapper> {
        if self.a_is_gened_last {
            self.phr_instance_a.as_mut()
        } else {
            self.phr_instance_b.as_mut()
        }
    }
    /// 本体を鳴らしている instance。最後に生成した instance がまだ本体に入っていなければ、もう一方
    fn loop_phr(&self, crnt_: &CrntTick) -> Option<&PhrLoopWrapper> {
        let (last, other) = if self.a_is_gened_last {
            (&self.phr_instance_a, &self.phr_instance_b)
        } else {
            (&self.phr_instance_b, &self.phr_instance_a)
        };
        let last = last.as_ref()?;
        if crnt_.tick >= last.body_start {
            Some(last)
        } else {
            other.as_ref()
        }
    }
    /// 最後に生成した instance の、次のループを決める時点（次のループの instance の開始）
    fn loop_decision(&self) -> Option<AbsTick> {
        let w = self.crnt_phr()?;
        if w.decided {
            None
        } else {
            // 次のループは必ず Normal（phr_stock[0]）から作る
            Some(self.next_body(w) + (-self.phr_stock[0].lead))
        }
    }
    /// w が鳴り終わったあと、次に Normal（phr_stock[0]）の本体を始める時点。
    /// 自分に戻るときも、Variation などから戻るときも、始まる側（Normal）の nobar で決める
    /// - nobar() なし: 鳴り終わったあとの最初の小節頭から（そこまで休む）
    /// - nobar(): 鳴り終わった直後から
    fn next_body(&self, w: &PhrLoopWrapper) -> AbsTick {
        if self.phr_stock[0].phr.nobar {
            w.body_end
        } else {
            w.end_msr_top
        }
    }
    /// 小節指定・Variation の開始を決める時点（その instance の開始）
    fn reserved_decision(&self, body: AbsTick, vari: &PhraseAs) -> AbsTick {
        let lead = self
            .exists_same_vari(vari)
            .map_or(0, |idx| self.phr_stock[idx].lead);
        body + (-lead)
    }
    /// ana のみのイベントを受信した場合の処理
    fn rcv_ana(&mut self, ana: Vec<AnaEvt>, crnt_: &CrntTick) {
        for evt in ana {
            if let AnaEvt::Exp(ae) = evt {
                match ae.atype {
                    ExpType::Amp => {
                        let target_amp = ae.value;

                        // tick フィールドで修飾子をチェック
                        // - AMP_CHANGE_IMMEDIATE (0): 即時変更
                        // - AMP_REACH_NEXT_BAR (-1): 次の小節頭で到達
                        // - AMP_CRESCENDO_COND (-2): 条件付きクレシェンド
                        // - AMP_DIMINUENDO_COND (-3): 条件付きディミニエンド
                        if ae.tick == AMP_REACH_NEXT_BAR
                            || ae.tick == AMP_CRESCENDO_COND
                            || ae.tick == AMP_DIMINUENDO_COND
                        {
                            // tick ベースの遷移：条件判定と end_tick を計算して呼ぶ
                            self.set_amp_with_transition(target_amp, ae.tick, crnt_);
                        } else {
                            if let Some(inst_a) = &self.phr_instance_a {
                                inst_a
                                    .phrase
                                    .borrow_mut()
                                    .set_phrase_amp_immediate(target_amp);
                            }
                            if let Some(inst_b) = &self.phr_instance_b {
                                inst_b
                                    .phrase
                                    .borrow_mut()
                                    .set_phrase_amp_immediate(target_amp);
                            }
                        }
                        self.replace_stock_amp_ev(target_amp);
                    }
                    ExpType::Artic => {
                        // 二つの Phrase Loop インスタンスの両方に artic をセット
                        if let Some(inst_a) = &self.phr_instance_a {
                            inst_a.phrase.borrow_mut().set_artic_rate(ae.value as i32);
                        }
                        if let Some(inst_b) = &self.phr_instance_b {
                            inst_b.phrase.borrow_mut().set_artic_rate(ae.value as i32);
                        }
                        self.replace_stock_artic_ev(ae.value);
                    }
                    _ => {}
                }
            }
        }
    }

    /// 振幅遷移を設定: 現在の tick から小節終わりまで
    fn set_amp_with_transition(&self, target_amp: i16, modifier: i16, crnt_: &CrntTick) {
        let end_tick = crnt_.tick_for_onemsr - 1;

        // 条件判定：
        // - AMP_REACH_NEXT_BAR (-1): 常に遷移開始
        // - AMP_CRESCENDO_COND (-2): 現在の amp <= target_amp なら遷移開始
        // - AMP_DIMINUENDO_COND (-3): 現在の amp >= target_amp なら遷移開始

        //let crnt_inst = self.loop_phr(crnt_).unwrap();
        for inst in [self.phr_instance_a.as_ref(), self.phr_instance_b.as_ref()]
            .into_iter()
            .flatten()
        {
            let mut phr = inst.phrase.borrow_mut();
            let crnt_amp = phr.get_phrase_amp();

            let should_transition = match modifier {
                AMP_REACH_NEXT_BAR => true,
                AMP_CRESCENDO_COND => crnt_amp <= target_amp,
                AMP_DIMINUENDO_COND => crnt_amp >= target_amp,
                _ => false, // AMP_CHANGE_IMMEDIATE: 即座に変更
            };

            if should_transition && inst.is_crnt(crnt_) {
                phr.set_phrase_amp_until_tick(target_amp, end_tick, crnt_);
            } else {
                phr.set_phrase_amp_immediate(target_amp);
            }
        }
    }
    fn replace_stock_amp_ev(&mut self, amp: i16) {
        self.phr_stock.iter_mut().for_each(|st| {
            let phr = &mut st.phr;
            if let Some(AnaEvt::Exp(ae)) = phr
                .ana
                .iter_mut()
                .find(|ana| matches!(ana, AnaEvt::Exp(ae) if ae.atype == ExpType::Amp))
            {
                // 既に Amp の Exp イベントがある場合は、値を更新
                ae.tick = AMP_CHANGE_IMMEDIATE; // 即時変更に設定
                ae.value = amp;
            } else {
                // Amp の Exp イベントがない場合は、新たに追加
                phr.ana.push(AnaEvt::Exp(AnaExpEvt {
                    atype: ExpType::Amp,
                    tick: AMP_CHANGE_IMMEDIATE, // 即時変更に設定
                    value: amp,
                    ..Default::default()
                }));
            }
        });
    }
    fn replace_stock_artic_ev(&mut self, artic: i16) {
        self.phr_stock.iter_mut().for_each(|st| {
            let phr = &mut st.phr;
            if let Some(AnaEvt::Exp(ae)) = phr
                .ana
                .iter_mut()
                .find(|ana| matches!(ana, AnaEvt::Exp(ae) if ae.atype == ExpType::Artic))
            {
                // 既に Artic の Exp イベントがある場合は、値を更新
                ae.value = artic;
            } else {
                // Artic の Exp イベントがない場合は、新たに追加
                phr.ana.push(AnaEvt::Exp(AnaExpEvt {
                    atype: ExpType::Artic,
                    value: artic,
                    ..Default::default()
                }));
            }
        });
    }
    /// Phrase Loop 追加メッセージ受信時、現在の状況に応じて、Phrase を生成する
    fn append_phrase(
        &mut self,
        msg: PhrData,
        crnt_: &CrntTick,
        estk_: &mut ElapseStack,
        pbp: PartBasicPrm,
        during_play: bool,
    ) {
        let mut stock = PhrStock::with_margin(msg);

        match stock.phr.vari.clone() {
            PhraseAs::Normal => {
                #[cfg(feature = "verbose")]
                println!("PhrLoopManager::append_phrase: id: {:?}", self.loop_id);
                let start = stock.phr.start;
                if !during_play {
                    if start == PhrStart::Resend {
                        stock.phr.start = self.phr_stock[0].phr.start; // 始まり方は変えない
                    }
                    self.phr_stock[0] = stock;
                    self.phr_idx = 0;
                } else if let PhrStart::Msr(msr) = start {
                    self.rcv_msr_start(msr, stock, crnt_.tick, estk_, pbp);
                } else if start == PhrStart::Resend
                    && let Some((_, waiting)) = &mut self.msr_start
                {
                    // 送り直したのは、小節の予定で始まるのを待っているフレーズ
                    *waiting = stock;
                } else {
                    self.phr_stock[0] = stock;
                    self.start_normal(start, crnt_.tick, estk_, pbp);
                }
            }
            PhraseAs::Variation(_v) => {
                // Variation Phrase
                if let Some(idx) = self.exists_same_vari(&stock.phr.vari) {
                    self.phr_stock[idx] = stock; // 上書き
                } else {
                    self.phr_stock.push(stock); // 新規追加
                }
            }
            PhraseAs::Measure(_m) => {
                // Measure 指定 Phrase
                self.phr_stock.push(stock);
            }
        }
    }
    /// 再生を始めたときの、最初の Normal。前の小節から始まっていたもの（Past）は、途中から鳴らす
    fn start_from_stock(&mut self, body: AbsTick, estk: &mut ElapseStack, pbp: PartBasicPrm) {
        match std::mem::take(&mut self.phr_stock[0].phr.start) {
            PhrStart::Past { tick, .. } if tick > 0 => {
                if let Some(passed) = self.phr_stock[0].tick_in_loop(tick) {
                    let from = body + (-1); // body からの音は鳴らす
                    self.gen_instance_after(body + (-passed), from, estk, pbp);
                }
            }
            _ => self.gen_instance(body, estk, pbp),
        }
    }
    /// 再生中に、小節の予定から送られた Normal（空のものを含む）を受け取った
    fn rcv_msr_start(
        &mut self,
        msr: i32,
        stock: PhrStock,
        now: AbsTick,
        estk: &mut ElapseStack,
        pbp: PartBasicPrm,
    ) {
        let body = estk.tg().meter_map().msr_top(msr);
        let in_time = now < body + (-stock.lead);
        self.msr_start = Some((body, stock));
        if !in_time {
            self.begin_msr_start(Some(now), estk, pbp);
        }
    }
    /// 小節の予定から送られた Normal に切り替える。鳴っているフレーズは、その小節頭で切る。
    /// 送られるのが遅かったときは、late に今の時点を渡す。その小節頭から始まっていたものとして、今より後の音だけを鳴らす
    fn begin_msr_start(
        &mut self,
        late: Option<AbsTick>,
        estk: &mut ElapseStack,
        pbp: PartBasicPrm,
    ) {
        let Some((body, stock)) = self.msr_start.take() else {
            return;
        };
        let now = late.unwrap_or(body);
        let at = body.max(now);
        let empty = stock.is_empty();
        self.phr_stock[0] = if empty { PhrStock::empty() } else { stock };
        // その時点で Variation が鳴るなら、最後まで鳴らし、そのあと頭から
        let vari_reserved = matches!(self.reserved_start, Some((t, _)) if t <= at);
        let vari_playing = self.phr_idx != 0
            && self
                .crnt_phr()
                .is_some_and(|w| w.body_start <= at && at < w.body_end);
        if vari_reserved || vari_playing {
            return;
        }
        self.phr_idx = 0;
        self.new_phrase = false;
        if empty {
            self.end_phrase(at);
        } else if late.is_none() {
            self.gen_instance(body, estk, pbp);
        } else if now < body {
            self.gen_instance_after(body, now, estk, pbp);
        } else if let Some(passed) = self.phr_stock[0].tick_in_loop(now - body) {
            self.gen_instance_after(now + (-passed), now, estk, pbp);
        } else {
            self.end_phrase(at); // もう鳴り終わっているはず
        }
    }
    /// 鳴っているフレーズを at で終わらせ、次のループは作らない
    fn end_phrase(&mut self, at: AbsTick) {
        for inst in [self.phr_instance_a.as_mut(), self.phr_instance_b.as_mut()]
            .into_iter()
            .flatten()
        {
            inst.decided = true;
            inst.phrase.borrow_mut().cut_at(at);
        }
        self.cancel_ties(at);
        self.del_at = Some(at);
    }
    /// at かそれより後に始まるフレーズのタイで、伸ばした音を元に戻す
    fn cancel_ties(&self, at: AbsTick) {
        for inst in [self.phr_instance_a.as_ref(), self.phr_instance_b.as_ref()]
            .into_iter()
            .flatten()
        {
            inst.tie_target(at).borrow_mut().set_ties(at, &[]);
        }
    }
    /// 小節頭のあとで分かった、body から始まる Variation（0: なし）を予約する
    pub fn reserve_variation(&mut self, vari_num: usize, body: AbsTick) {
        let vari = PhraseAs::Variation(vari_num);
        if vari_num != 0 && self.exists_same_vari(&vari).is_some() {
            let gened = self.phr_stock[self.phr_idx].phr.vari == vari
                && self.crnt_phr().is_some_and(|w| w.body_start == body);
            if !gened {
                self.reserved_start = Some((body, vari));
            }
        } else if matches!(&self.reserved_start, Some((t, PhraseAs::Variation(_))) if *t == body) {
            self.reserved_start = None;
        }
    }
    /// 再生中に受け取った Normal（phr_stock[0] に入れたもの）を、start に従って始める
    fn start_normal(
        &mut self,
        start: PhrStart,
        now: AbsTick,
        estk: &mut ElapseStack,
        pbp: PartBasicPrm,
    ) {
        let next_top = estk.tg().meter_map().next_msr_top(now);
        let vari_playing = self.phr_idx != 0 && self.crnt_phr().is_some_and(|w| !w.decided);
        let vari_reserved = self.reserved_start.is_some();
        if vari_playing || vari_reserved {
            // Variation を最後まで鳴らし、そのあと頭から
            if vari_playing {
                self.switch_if_late(now, estk, pbp);
            }
            return;
        }
        self.phr_idx = 0;
        let waiting = std::mem::take(&mut self.new_phrase); // 入力済みのフレーズが、ループの終わりを待っていた
        let body = match self.crnt_phr() {
            // Phrase Loop がない
            None => next_top,
            // 本体の開始前（のりしろ）: 作り直す。新しい Phrase が nobar() でなければ小節頭から
            Some(w) if now < w.body_start => {
                if self.phr_stock[0].phr.nobar {
                    w.body_start
                } else {
                    estk.tg().meter_map().ceil_msr_top(w.body_start)
                }
            }
            // 本体の途中で、次のループを決める前
            Some(w) if !w.decided && now < w.body_end => {
                let period = w.body_end - w.body_start;
                let new_period = self.phr_stock[0].period();
                let in_last_msr = next_top >= w.body_end;
                let chase = match start {
                    PhrStart::LoopEnd | PhrStart::Msr(_) | PhrStart::Past { .. } => false,
                    // 長いフレーズを最後の小節で受け取ったときは、次の小節から鳴らすつもりの、違うフレーズかもしれない
                    PhrStart::Chase => {
                        new_period == period || (new_period > period && !in_last_msr)
                    }
                    PhrStart::Resend => !waiting && new_period >= period,
                };
                if chase {
                    self.chasing_play(now, estk, pbp);
                } else {
                    // 次のループから切り替える
                    self.new_phrase = true;
                    self.switch_if_late(now, estk, pbp);
                }
                return;
            }
            // 次のループを作らないと決めたあと: 今の本体の終わりか、次の小節頭から始める
            Some(w) if now < self.next_body(w) => self.next_body(w),
            Some(_) => next_top,
        };
        self.gen_instance_after(body, now, estk, pbp);
    }
    /// 弱起の長いフレーズに替わって、次のループを決める時点が過ぎていたら、今すぐ次のループを作る
    fn switch_if_late(&mut self, now: AbsTick, estk: &mut ElapseStack, pbp: PartBasicPrm) {
        if self.loop_decision().is_none_or(|dcs| dcs > now) {
            return;
        }
        let Some(w) = self.crnt_phr() else { return };
        let body = self.next_body(w);
        if let Some(w) = self.last_gen_mut() {
            w.decided = true;
        }
        self.phr_idx = 0;
        self.new_phrase = false;
        self.gen_instance_after(body, now, estk, pbp);
    }
    /// body から本体を始める instance を作る。now までに鳴らすはずだった音（弱起など）は鳴らさない
    fn gen_instance_after(
        &mut self,
        body: AbsTick,
        now: AbsTick,
        estk: &mut ElapseStack,
        pbp: PartBasicPrm,
    ) {
        let midway = (now >= body).then_some(now);
        self.make_instance(body, midway, estk, pbp);
        if let Some(nw) = self.last_gen_mut()
            && nw.origin < now
        {
            nw.phrase.borrow_mut().set_forward(now - nw.origin + 1);
        }
    }
    /// Phrase = [] の時の処理
    fn empty_phrase(&mut self, msg: PhrData, crnt_: &CrntTick, estk_: &mut ElapseStack) {
        if let Some(idx) = self.exists_same_vari(&msg.vari) {
            if idx == 0 {
                // 0 の場合は、空の Phrase を入れ、phr_stock の要素数を0にしない
                self.phr_stock = vec![PhrStock::empty()];
            } else {
                self.phr_stock.remove(idx);
            }
            // 鳴っている Phrase Loop は次の小節頭で終わらせ、次のループは作らない
            let at = estk_.tg().meter_map().next_msr_top(crnt_.tick);
            self.end_phrase(at);
        }
    }
    fn exists_same_vari(&self, vari: &PhraseAs) -> Option<usize> {
        self.phr_stock.iter().position(|st| st.phr.vari == *vari)
    }
    /// 新しい Phrase を、今のループの本体の開始にそろえて、now の直後から鳴らす（追いかけ再生）。
    /// now は直前に処理した時点で、そこまでのイベントは今の instance が出している。
    /// 今の instance は置き換えで消え、すでに鳴っている音はそのまま鳴る
    fn chasing_play(&mut self, now: AbsTick, estk: &mut ElapseStack, pbp: PartBasicPrm) {
        let Some(w) = self.crnt_phr() else {
            return;
        };
        self.gen_instance_after(w.body_start, now, estk, pbp);
    }
    /// 本体の途中から鳴らすとき、フレーズ先頭のタイはつなげない（その長さだけ休む）。
    /// 同じ時点から始まる、先頭のタイが同じフレーズを差し替えるとき（Resend など）は、
    /// 今までのつながりをそのままにして、つながっている相手を返す。ほかは、now より後のタイを取り消す
    fn keep_ties(&self, body: AbsTick, now: AbsTick) -> Option<Rc<RefCell<PhraseLoop>>> {
        let head_ties = &self.phr_stock[self.phr_idx].phr.head_ties;
        let insts = || {
            [&self.phr_instance_a, &self.phr_instance_b]
                .into_iter()
                .flatten()
        };
        let src = insts()
            .find(|w| w.body_start == body && w.head_ties == *head_ties)
            .and_then(|w| w.tie_src.clone());
        if src.is_none() {
            self.cancel_ties(now + 1);
        } else if let Some(at) = insts().map(|w| w.body_start).filter(|b| *b > body).min() {
            self.cancel_ties(at);
        }
        src
    }
    /// phr_stock[phr_idx] から、body の時点で本体を始める instance を、A/B 交互に生成する。
    /// body の時点かそれより後から本体を始める instance は置き換え、それより前からの instance は body で終わらせる
    fn gen_instance(&mut self, body: AbsTick, estk: &mut ElapseStack, pbp: PartBasicPrm) {
        self.make_instance(body, None, estk, pbp);
    }
    /// gen_instance の本体。midway: 本体の途中から鳴らすときの、今の時点
    fn make_instance(
        &mut self,
        body: AbsTick,
        midway: Option<AbsTick>,
        estk: &mut ElapseStack,
        pbp: PartBasicPrm,
    ) {
        if self.phr_idx >= self.phr_stock.len() {
            self.phr_idx = 0;
        }
        let kept_src = midway.and_then(|now| self.keep_ties(body, now));

        fn retire(inst: &mut Option<PhrLoopWrapper>, body: AbsTick) {
            if let Some(w) = inst {
                if w.body_start >= body {
                    w.set_destroy();
                    *inst = None;
                } else {
                    w.phrase.borrow_mut().cut_at(body);
                }
            }
        }
        retire(&mut self.phr_instance_a, body);
        retire(&mut self.phr_instance_b, body);
        self.del_at = None;

        let use_a = match (&self.phr_instance_a, &self.phr_instance_b) {
            (None, Some(_)) => true,
            (Some(_), None) => false,
            _ => !self.a_is_gened_last,
        };
        // 現在の Phrase Data を取得（コピーせず参照する）
        let stock = &self.phr_stock[self.phr_idx];
        let beat_tick = estk.tg().get_beat_tick();
        let evts = beat_filter(&stock.phr.evts, estk.get_bpm(), beat_tick.0, beat_tick.1); // Beat Filter 処理

        // 前のフレーズの音を、先頭のタイで伸ばす
        let tie_src = if midway.is_some() {
            kept_src
        } else {
            [&self.phr_instance_a, &self.phr_instance_b]
                .into_iter()
                .flatten()
                .max_by_key(|w| w.body_start)
                .map(|w| Rc::clone(w.tie_target(body)))
                .inspect(|src| src.borrow_mut().set_ties(body, &stock.phr.head_ties))
        };

        // Phrase Loop Wrapper を生成
        let mut pinst = PhrLoopWrapper::new(
            body,
            pbp,
            self.loop_id + 1, // loop_id をインクリメント
            self.turnnote,
            self.inst_part,
            (stock, evts),
            estk.tg().meter_map(),
        );
        pinst.tie_src = tie_src.filter(|_| !pinst.head_ties.is_empty());
        let elps: Rc<RefCell<dyn Elapse>> = pinst.phrase.clone();
        estk.add_elapse(elps);
        if use_a {
            self.phr_instance_a = Some(pinst);
        } else {
            self.phr_instance_b = Some(pinst);
        }
        self.a_is_gened_last = use_a;
        self.loop_id += 1; // loop_id をインクリメント
    }
    fn del_a(&mut self) {
        if let Some(inst_a) = &self.phr_instance_a {
            inst_a.set_destroy();
        }
        self.phr_instance_a = None;
    }
    fn del_b(&mut self) {
        if let Some(inst_b) = &self.phr_instance_b {
            inst_b.set_destroy();
        }
        self.phr_instance_b = None;
    }
}
