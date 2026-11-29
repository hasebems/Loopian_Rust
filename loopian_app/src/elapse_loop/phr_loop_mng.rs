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
use crate::elapse::elapse_base::*;
use crate::elapse::elapse_part::*;
use crate::elapse::stack_elapse::ElapseStack;
use crate::elapse::tickgen::CrntTick;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum LoopPhase {
    BeforeBeginPhr,      // Phrase Loop の開始前
    DuringBeginPhr,      // Phrase Loop の開始時
    AfterBeginCnct,      // Phrase Loop の begin_cnct 後の小節
    OneBarBeforeEndCnct, // Phrase Loop の end_cnct 前の小節
    BeforeEndPtr,        // Phrase Loop の end_cnct 後の小節
}
//*******************************************************************
//          Phrase Loop Wrapper Struct
//*******************************************************************
#[derive(Clone)]
struct PhrLoopWrapper {
    pub begin_phr: i32, // measure number / first measure number
    pub end_cnct: i32,  // measure number
    pub whole_tick: i32,
    pub max_loop_msr: i32, // from whole_tick
    pub auftakt: i16,      // !0: auftaktあり
    pub do_loop: bool,     // true: Phrase Loop, false: Phrase
    pub phrase: Rc<RefCell<PhraseLoop>>,
}
impl PhrLoopWrapper {
    pub fn new(
        //crnt_: &CrntTick,
        tick_for_onemsr: i32,
        crnt_msr: i32,
        pbp: PartBasicPrm,
        loop_id: u32,
        turnnote: i16,
        inst_part: InstPart,
        (phr_stock, evts): (&PhrData, Vec<PhrEvt>), // evts: phr_stock.evts に Beat Filter をかけたもの
    ) -> Self {
        let mut repeat_tick = phr_stock.whole_tick as i32;
        let max_loop_msr = if repeat_tick == 0 {
            0
        } else {
            repeat_tick -= 2 * tick_for_onemsr; // 2 小節分
            if repeat_tick > 0 {
                let plus_one = if repeat_tick % tick_for_onemsr == 0 {
                    0
                } else {
                    1
                };
                (repeat_tick / tick_for_onemsr) + plus_one
            } else {
                0
            }
        };
        #[cfg(feature = "verbose")]
        println!(
            "**** PhrLoopWrapper::new: loop_id: {}, whole_tick: {}, max_loop_msr: {}",
            loop_id, repeat_tick, max_loop_msr
        );
        let phrase = PhraseLoop::new(
            loop_id,
            pbp.part_num,
            PhraseLoopParam::new(
                pbp.keynote,
                crnt_msr,
                evts,
                phr_stock.ana.to_vec(),
                phr_stock.whole_tick as i32,
                turnnote,
                inst_part,
            ),
        );
        Self {
            begin_phr: crnt_msr,
            end_cnct: crnt_msr + max_loop_msr + 1,
            whole_tick: phr_stock.whole_tick as i32,
            max_loop_msr,
            auftakt: phr_stock.auftakt,
            do_loop: phr_stock.do_loop,
            phrase: Rc::clone(&phrase),
        }
    }
    /// 現在の PhraseLoop の状態を返す
    pub fn crnt_phase(&self, crnt_: &CrntTick) -> LoopPhase {
        if crnt_.msr < self.begin_phr {
            LoopPhase::BeforeBeginPhr
        } else if crnt_.msr == self.begin_phr {
            LoopPhase::DuringBeginPhr
        } else if crnt_.msr < self.end_cnct - 1 {
            LoopPhase::AfterBeginCnct
        } else if crnt_.msr == self.end_cnct - 1 {
            LoopPhase::OneBarBeforeEndCnct
        } else if crnt_.msr == self.end_cnct {
            LoopPhase::BeforeEndPtr
        } else {
            // その他の状態
            LoopPhase::BeforeBeginPhr
        }
    }
    fn set_destroy(&self) {
        // PhraseLoop の destroy をセット
        self.phrase.borrow_mut().set_destroy();
    }
    fn is_crnt(&self, crnt_: &CrntTick) -> bool {
        let phase = self.crnt_phase(crnt_);
        phase == LoopPhase::AfterBeginCnct || phase == LoopPhase::OneBarBeforeEndCnct
    }
}

//*******************************************************************
//          Phrase Loop Manager Struct
//*******************************************************************
#[derive(PartialEq, Copy, Clone)]
enum NewPhraseEvent {
    WithChasing,    // 追いかけ再生を行う新しい Phrase の生成
    WithoutChasing, // 追いかけ再生を行わない新しい Phrase の生成
}
pub struct PhrLoopManager {
    loop_id: u32,            // loop sid
    phr_stock: Vec<PhrData>, // 0: Normal
    phr_idx: usize,          // 0: Normal, 現在再生されている phr_stock の index
    inst_part: InstPart,
    phr_instance_a: Option<PhrLoopWrapper>,
    phr_instance_b: Option<PhrLoopWrapper>,
    vari_reserve: Option<usize>, // 1-9: rsv, None: Normal
    a_is_gened_last: bool,       // true: instance_a, false: instance_b
    begin_phr_ev: bool,
    new_phrase: Option<NewPhraseEvent>, // 新しい Phrase の生成イベント
    del_a_ev: bool,                     // instance_a を削除するイベント
    del_b_ev: bool,                     // instance_b を削除するイベント
    turnnote: i16,
    keynote_stock: Option<u8>, // 0-11
}
impl PhrLoopManager {
    pub fn new(inst_part: InstPart) -> Self {
        Self {
            loop_id: 0,
            phr_stock: vec![PhrData::empty()],
            phr_idx: 0,
            inst_part,
            phr_instance_a: None,
            phr_instance_b: None,
            vari_reserve: None,
            a_is_gened_last: false,
            begin_phr_ev: false,
            new_phrase: None, // 新しい Phrase の生成イベント
            del_a_ev: false,
            del_b_ev: false,
            turnnote: DEFAULT_TURNNOTE,
            keynote_stock: None, // 0-11
        }
    }
    pub fn msrtop(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack, pbp: PartBasicPrm) {
        self.delete_by_del_ev();
        // Phrase Loop の状態を確認し、新 Phrase の再生開始処理などを行う
        if let Some(idx) = self.exists_msr_phr(crnt_) {
            // Measure 指定がある場合
            self.phr_idx = idx;
            self.gen_phr_alternately(crnt_, estk, pbp, None);
        } else if let Some(vr) = self.vari_reserve
            && let Some(idx) = self.exists_vari_phr(vr)
        {
            // Variation 指定がある場合
            self.phr_idx = idx;
            self.gen_phr_alternately(crnt_, estk, pbp, None);
            self.vari_reserve = None; // 予約をリセット
        } else if self.begin_phr_ev {
            // この小節が begin_phr になるとき
            self.gen_phr_alternately(crnt_, estk, pbp, None); // Alternate
            self.begin_phr_ev = false;
        } else if self.if_end_prpr(crnt_) {
            // この小節が end_prpr になるとき
            if self.phr_idx != 0 {
                // Variation の最後の小節の場合
                self.phr_idx = 0; // 0: Normal
                self.gen_phr_alternately(crnt_, estk, pbp, None); // Alternate
            } else if let Some(event) = self.new_phrase {
                // new_phrase の場合
                self.new_phrase = None; // 新しい Phrase の生成イベントをリセット
                match event {
                    NewPhraseEvent::WithChasing => {
                        // prpr が始まる追いかけ再生は alternate 再生を同時に二つ行う
                        self.chasing_play(crnt_, estk, pbp);
                        self.gen_phr_alternately(crnt_, estk, pbp, None); // Alternate
                    }
                    NewPhraseEvent::WithoutChasing => {
                        self.gen_phr_alternately(crnt_, estk, pbp, None); // Alternate
                    }
                }
            } else if self.do_loop() {
                // Loop 指定の場合
                self.gen_phr_alternately(crnt_, estk, pbp, None); // Alternate
            }
        } else if let Some(event) = self.new_phrase
            && event == NewPhraseEvent::WithChasing
        {
            // 追いかけ再生フラグが立っているとき
            self.chasing_play(crnt_, estk, pbp);
            self.delete_by_del_ev(); // 削除イベントのあるインスタンスを削除
            self.new_phrase = None; // 新しい Phrase の生成イベントをリセット
        }

        // key が変更されている場合
        if let Some(knt) = self.keynote_stock {
            self.change_newkey(knt);
            self.keynote_stock = None; // 予約をリセット
        }
        //self._deb(crnt_); // デバッグ用
    }
    pub fn start(&mut self) {
        self.phr_idx = 0; // 0: Normal
        self.del_a();
        self.del_b();
        if self.phr_stock.len() >= self.phr_idx && self.phr_stock[self.phr_idx].whole_tick != 0 {
            // instance_a を使用
            self.begin_phr_ev = true;
        }
    }
    pub fn sync(&mut self, crnt_: &CrntTick, estk_: &mut ElapseStack, pbp: PartBasicPrm) {
        self.phr_idx = 0; // 0: Normal
        self.gen_phr_alternately(crnt_, estk_, pbp, None); // Alternate
    }
    pub fn stop(&mut self) {
        self.vari_reserve = None;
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
            if msg.ana.is_empty() {
                // phrase = [] かつ ana = [] のときは、Phrase Loop を削除する
                self.empty_phrase(msg);
            } else {
                self.rcv_ana(msg.ana, crnt_);
            }
        } else {
            // Phrase 入力イベントがあった場合
            self.append_phrase(msg, crnt_, estk_, pbp, during_play);
        }
    }
    pub fn get_phr(&self) -> Option<&Rc<RefCell<PhraseLoop>>> {
        if self.a_is_gened_last {
            if let Some(inst) = &self.phr_instance_a {
                return Some(&inst.phrase);
            }
        } else if let Some(inst) = &self.phr_instance_b {
            return Some(&inst.phrase);
        }
        None
    }
    /// GUI で表示する Phrase Loop の小節数を返す
    pub fn gen_msrcnt(&self, crnt_: &CrntTick) -> Option<(i32, i32)> {
        if let Some(phrloop) = self.loop_phr(crnt_) {
            let denomirator = phrloop.max_loop_msr;
            let numerator = crnt_.msr - phrloop.phrase.borrow().first_msr_num();
            if denomirator == 0 {
                return None; // denominator が 0 の場合は None を返す
            }
            if numerator <= 0 {
                return Some((1, denomirator));
            }
            //format!("{}/{}", numerator, denomirator)
            Some((numerator, denomirator))
        } else {
            None
        }
    }
    pub fn del_phrase(&mut self) {
        self.del_a();
        self.del_b();
        self.phr_stock = vec![PhrData::empty()];
        self.phr_idx = 0;
        self.vari_reserve = None;
        self.a_is_gened_last = true; // instance_a を使用
        self.begin_phr_ev = false;
    }
    pub fn set_turnnote(&mut self, tn: i16) {
        self.turnnote = tn;
    }
    pub fn reserve_vari(&mut self, vari_num: usize) {
        if vari_num != 0 {
            self.vari_reserve = Some(vari_num); // 1-9
        }
    }
    pub fn whole_tick(&self) -> i32 {
        if let Some(phr) = self.crnt_phr() {
            phr.whole_tick
        } else {
            0
        }
    }
    pub fn auftakt(&self) -> i16 {
        if let Some(phr) = self.crnt_phr() {
            phr.auftakt
        } else {
            0
        }
    }
    pub fn do_loop(&self) -> bool {
        if let Some(inst) = self.crnt_phr() {
            inst.do_loop
        } else {
            false
        }
    }
    pub fn set_keynote_stock(&mut self, knt: u8) {
        self.keynote_stock = Some(knt);
    }
    //---------------------------------------------------------------
    fn _deb(&self, _crnt_: &CrntTick) {
        if let (Some(inst_a), Some(inst_b)) =
            (self.phr_instance_a.as_ref(), self.phr_instance_b.as_ref())
        {
            let phase_a = inst_a.crnt_phase(_crnt_);
            let phase_b = inst_b.crnt_phase(_crnt_);
            println!(
                "UUUUnnnnn!!!:{:?}-{}/{:?}-{}",
                phase_a, inst_a.begin_phr, phase_b, inst_b.begin_phr
            );
        }
    }
    fn change_newkey(&mut self, knt: u8) {
        // Phrase Loop の key を変更する
        if let Some(inst_a) = &self.phr_instance_a {
            inst_a.phrase.borrow_mut().set_keynote(knt);
        }
        if let Some(inst_b) = &self.phr_instance_b {
            inst_b.phrase.borrow_mut().set_keynote(knt);
        }
    }
    fn crnt_phr(&self) -> Option<&PhrLoopWrapper> {
        if self.a_is_gened_last {
            if let Some(inst) = &self.phr_instance_a {
                return Some(inst);
            }
        } else if let Some(inst) = &self.phr_instance_b {
            return Some(inst);
        }
        None
    }
    fn loop_phr(&self, crnt_: &CrntTick) -> Option<&PhrLoopWrapper> {
        if self.a_is_gened_last {
            if let Some(inst_a) = &self.phr_instance_a {
                // a が DuringBeginPhr より後なら、a を返す
                let phase_a = inst_a.crnt_phase(crnt_);
                if phase_a != LoopPhase::DuringBeginPhr {
                    return Some(inst_a);
                } else if let Some(inst_b) = &self.phr_instance_b {
                    return Some(inst_b);
                }
                return None;
            }
        } else if let Some(inst_b) = &self.phr_instance_b {
            // b が DuringBeginPhr より後なら、b を返す
            let phase_b = inst_b.crnt_phase(crnt_);
            if phase_b != LoopPhase::DuringBeginPhr {
                return Some(inst_b);
            } else if let Some(inst_a) = &self.phr_instance_a {
                return Some(inst_a);
            }
            return None;
        }
        None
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

    /// 振幅遷移を設定: 1小節かけて段階的に到達
    fn set_amp_with_transition(&self, target_amp: i16, modifier: i16, crnt_: &CrntTick) {
        // dyn(<f), dyn(>p) の遷移は、1小節（tick_for_onemsr）かけて実行
        // phraseサイズに関わらず常に最大1小節分の遷移期間を確保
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
        self.phr_stock.iter_mut().for_each(|phr| {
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
        self.phr_stock.iter_mut().for_each(|phr| {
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
        // whole_tick: 前後に１小節分追加
        let msg = self.add_float_part(msg, crnt_.tick_for_onemsr as i16);

        match msg.vari {
            PhraseAs::Normal => {
                // Normal Phrase
                self.phr_stock[0] = msg;
                self.phr_idx = 0;
                let phase = self.get_crnt_phr_phase(crnt_);
                #[cfg(feature = "verbose")]
                println!("PhrLoopManager::append_phrase: id: {:?}", self.loop_id);
                if during_play {
                    match phase {
                        LoopPhase::BeforeBeginPhr | LoopPhase::DuringBeginPhr => {
                            // Phrase Loop の開始時
                            self.gen_phr_alternately(crnt_, estk_, pbp, None); // Replace
                        }
                        LoopPhase::AfterBeginCnct => {
                            // Phrase Loop の begin_cnct 後の小節
                            if self.whole_tick() <= self.phr_stock[0].whole_tick as i32 {
                                // 新しい Phrase の方が長い場合
                                self.new_phrase = Some(NewPhraseEvent::WithChasing);
                            } else {
                                self.new_phrase = Some(NewPhraseEvent::WithoutChasing);
                            }
                        }
                        LoopPhase::OneBarBeforeEndCnct => {
                            // Phrase Loop の end_cnct 前の小節
                            self.gen_phr_alternately(crnt_, estk_, pbp, None); // Alternate
                        }
                        //LoopPhase::BeforeEndPtr => {
                        _ => {
                            // Phrase Loop の end_cnct 以降の小節
                            self.gen_phr_alternately(crnt_, estk_, pbp, None); // Alternate
                        }
                    }
                }
            }
            PhraseAs::Variation(_v) => {
                // Variation Phrase
                if let Some(idx) = self.exists_same_vari(msg.vari.clone()) {
                    self.phr_stock[idx] = msg; // 上書き
                } else {
                    self.phr_stock.push(msg); // 新規追加
                }
            }
            PhraseAs::Measure(_m) => {
                // Measure 指定 Phrase
                self.phr_stock.push(msg);
            }
        }
        //self._deb(crnt_); // デバッグ用
    }
    /// Phrase Loop の削除イベントを処理する
    fn delete_by_del_ev(&mut self) {
        if self.del_a_ev {
            // instance_a を削除するイベント
            self.del_a();
            self.del_a_ev = false;
        }
        if self.del_b_ev {
            // instance_b を削除するイベント
            self.del_b();
            self.del_b_ev = false;
        }
    }
    /// Phrase = [] の時の処理
    fn empty_phrase(&mut self, msg: PhrData) {
        // phrase = [] の時の処理
        if let Some(idx) = self.exists_same_vari(msg.vari) {
            if idx == 0 {
                // 0 の場合は、空の Phrase を入れ、phr_stock の要素数を0にしない
                self.phr_stock = vec![PhrData::empty()];
            } else {
                self.phr_stock.remove(idx);
            }
            // 次に鳴る Phrase Loop のインスタンスを削除
            self.del_a_ev = true;
            self.del_b_ev = true;
        }
    }
    fn exists_same_vari(&self, vari: PhraseAs) -> Option<usize> {
        self.phr_stock.iter().enumerate().find_map(
            |(i, phr)| {
                if phr.vari == vari { Some(i) } else { None }
            },
        )
    }
    fn exists_msr_phr(&self, crnt_: &CrntTick) -> Option<usize> {
        for (i, phr) in self.phr_stock.iter().enumerate() {
            if phr.vari == PhraseAs::Measure((crnt_.msr as usize) + 1) {
                return Some(i);
            }
        }
        None
    }
    fn exists_vari_phr(&self, vari_num: usize) -> Option<usize> {
        for (i, phr) in self.phr_stock.iter().enumerate() {
            if phr.vari == PhraseAs::Variation(vari_num) {
                return Some(i);
            }
        }
        None
    }
    /// Phrase Loop が end prepare 小節かどうか
    fn if_end_prpr(&self, crnt_: &CrntTick) -> bool {
        if self.get_crnt_phr_phase(crnt_) == LoopPhase::OneBarBeforeEndCnct {
            // Phrase Loop の end_cnct 前の小節
            return true;
        }
        false
    }
    /// 変更前後の Phrase Loop の条件を確認し、追いかけ再生を行う
    fn chasing_play(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack, pbp: PartBasicPrm) {
        // Phrase Loop の begin_cnct から追いかけ再生
        if let Some(phr_now) = self.crnt_phr() {
            let elapsed_msr = crnt_.msr - phr_now.begin_phr;
            self.gen_phr_alternately(crnt_, estk, pbp, Some(phr_now.begin_phr));
            // 新しい Phrase を早送りする
            if let Some(phr_nxt) = self.crnt_phr() {
                phr_nxt
                    .phrase
                    .borrow_mut()
                    .set_forward(crnt_, elapsed_msr, estk.tg().meter_map());
            }
        }
    }
    /// 前後に１小節分の余白を追加
    fn add_float_part(&self, mut msg: PhrData, tick_for_onemsr: i16) -> PhrData {
        if msg.whole_tick != 0 {
            if msg.auftakt == 0 {
                msg.whole_tick += 2 * tick_for_onemsr; // 2 小節分
                msg.evts.iter_mut().for_each(|evt| {
                    evt.set_tick(evt.tick() + tick_for_onemsr); // 1 小節分
                });
                msg.ana.iter_mut().for_each(|ana| {
                    ana.set_tick(ana.tick() + tick_for_onemsr); // 1 小節分
                });
            } else {
                // auftakt がある場合は、後ろに１小節分だけ追加
                msg.whole_tick += tick_for_onemsr;
            }
        }
        msg
    }
    /// 現在の PhraseLoop の状態を返す
    fn get_crnt_phr_phase(&self, crnt_: &CrntTick) -> LoopPhase {
        if let Some(phr) = self.crnt_phr() {
            return phr.crnt_phase(crnt_);
        }
        LoopPhase::BeforeBeginPhr
    }
    /// 現在動作中の instance とは違う PhrLoopWrapper を生成する(交互)
    fn gen_phr_alternately(
        &mut self,
        crnt_: &CrntTick,
        estk: &mut ElapseStack,
        pbp: PartBasicPrm,
        replace_msr: Option<i32>, // 置き換える小節番号
    ) {
        let crnt_msr = replace_msr.unwrap_or(crnt_.msr);

        // 上書きをするべきかどうかを確認
        let mut overwrite_a = false; // 置き換えフラグ
        let mut overwrite_b = false; // 置き換えフラグ
        if let Some(inst_a) = &self.phr_instance_a
            && inst_a.begin_phr == crnt_msr
        {
            overwrite_a = true; // instance_a を置き換える
            inst_a.set_destroy();
        }
        if let Some(inst_b) = &self.phr_instance_b
            && inst_b.begin_phr == crnt_msr
        {
            overwrite_b = true; // instance_b を置き換える
            inst_b.set_destroy();
        }

        // 現在の Phrase Data を取得（コピーせず参照する）
        let phr_stock = &self.phr_stock[self.phr_idx];
        let beat_tick = estk.tg().get_beat_tick();
        let evts = beat_filter(&phr_stock.evts, estk.get_bpm(), beat_tick.0, beat_tick.1); // Beat Filter 処理

        // Phrase Loop Wrapper を生成
        let pinst = PhrLoopWrapper::new(
            crnt_.tick_for_onemsr,
            crnt_msr,
            pbp,
            self.loop_id + 1, // loop_id をインクリメント
            self.turnnote,
            self.inst_part,
            (phr_stock, evts),
        );
        if self.a_is_gened_last || overwrite_b {
            // instance_b を使用
            self.a_is_gened_last = false;
            self.phr_instance_b = Some(pinst.clone());
            estk.add_elapse(pinst.phrase);
            self.del_b_ev = false;
            self.del_a_ev = true; // instance_a を削除するイベント
        } else if !self.a_is_gened_last || overwrite_a {
            // instance_a を使用
            self.a_is_gened_last = true;
            self.phr_instance_a = Some(pinst.clone());
            estk.add_elapse(pinst.phrase);
            self.del_a_ev = false;
            self.del_b_ev = true; // instance_b を削除するイベント
        }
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
