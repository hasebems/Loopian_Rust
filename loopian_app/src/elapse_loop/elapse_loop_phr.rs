//  Created by Hasebe Masahiko on 2023/01/31
//  Copyright (c) 2023 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use std::cell::RefCell;
use std::rc::Rc;

use super::elapse_broken_ptn::BrokenPattern;
use super::elapse_cluster_ptn::ClusterPattern;
use super::floating_tick::FloatingTick;
use super::note_translation::*;
use crate::cmd::{txt2seq_cmps, txt2seq_cmps::*};
use crate::common::lpnlib::*;
use crate::elapse::elapse_base::*;
use crate::elapse::elapse_note::*;
use crate::elapse::meter_map::{AbsTick, MeterMap};
use crate::elapse::stack_elapse::ElapseStack;
use crate::elapse::tickgen::CrntTick;

//*******************************************************************
//          Phrase Loop Parameter
//*******************************************************************
pub struct PhraseLoopParam {
    keynote: u8,
    origin: AbsTick,
    phr: Vec<PhrEvt>,
    ana: Vec<AnaEvt>,
    whole_tick: i32,
    turnnote: i16,
    inst_part: InstPart,
}
impl PhraseLoopParam {
    pub fn new(
        keynote: u8,
        origin: AbsTick,
        phr: Vec<PhrEvt>,
        ana: Vec<AnaEvt>,
        whole_tick: i32,
        turnnote: i16,
        inst_part: InstPart,
    ) -> Self {
        Self {
            keynote,
            origin,
            phr,
            ana,
            whole_tick,
            turnnote,
            inst_part,
        }
    }
}
struct NoteEventPrm {
    trace: usize,
    ev: NoteEvt,           // ev: ['note', tick, duration, note, velocity
    ev_idx: usize,         // イベントの番号
    note_idxs: Vec<usize>, // イベントの中の、どの音か（変換して同じ音になったら、複数）
    trans_note: u8,
    deb_txt: String,
}
/// 最後に作ったイベントの音。次のフレーズの先頭のタイで、長さを変えることがある
struct MadeNote {
    ev_idx: usize,
    note_idxs: Vec<usize>,
    dur: i32,
    org_dur: i32, // タイがないときの音価
    note: Rc<RefCell<dyn Elapse>>,
}
/// タイで伸ばした、最後のイベント
struct TiedEvt {
    ev_idx: usize,
    lens: Vec<(i32, i16)>, // 音ごとの (音価, artic)
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct AmpTransition {
    target_measure: i32,
    start_tick: i32,
    end_tick: i32,
    start_amp: i16,
    target_amp: i16,
}
//*******************************************************************
//          Phrase Loop Struct
//*******************************************************************
pub struct PhraseLoop {
    id: ElapseId,
    priority: ElapsePriority,

    phrase: Vec<PhrEvt>,
    analys: Vec<AnaEvt>,
    keynote: u8,
    play_counter: usize,
    next_tick_in_phrase: i32,
    last_note: i16,
    noped: bool,
    inst_part: InstPart,
    turnnote: i16,
    para_root_base: i16,
    same_time_stuck: Vec<(u8, String)>,
    artic_rate: i32,
    phrase_amp: i16,
    amp_transition: Option<AmpTransition>,
    last_elapsed_tick: i32,
    flt: FloatingTick,             //  FloatingTick を保持する
    ties: Vec<(AbsTick, HeadTie)>, // 次からのフレーズの先頭のタイと、その始まりの時点（時点の順）
    tied: Option<TiedEvt>,
    made: Vec<MadeNote>,

    // for super's member
    whole_tick: i32,
    destroy: bool,
    origin: AbsTick,      //   データの tick 0 の絶対 tick
    cut: Option<AbsTick>, //   この時点（記譜上）からあとのイベントは鳴らさない（次の instance に譲る）
    next: NextTick,       //   次に呼ばれる時点
}
//*******************************************************************
//          Phrase Loop Implementation
//*******************************************************************
impl PhraseLoop {
    const EACH_DISPERSE: i32 = 60; // Tick の散らし幅の単位

    pub fn new(sid: u32, pid: u32, prm: PhraseLoopParam) -> Rc<RefCell<Self>> {
        let noped = get_noped(&prm.ana);
        let para_root_base = get_para_root_base(&prm.ana);
        let artic_rate = get_artic_rate(&prm.ana, false);
        let phrase_amp = get_amp(&prm.ana);

        Rc::new(RefCell::new(Self {
            id: ElapseId {
                pid,
                sid,
                elps_type: ElapseType::TpPhraseLoop,
            },
            priority: PRI_PHR_LOOP,
            phrase: prm.phr,
            analys: prm.ana,
            keynote: prm.keynote,
            play_counter: 0,
            next_tick_in_phrase: 0,
            last_note: INVALID as i16,
            noped,
            inst_part: prm.inst_part,
            turnnote: prm.turnnote,
            para_root_base,
            same_time_stuck: Vec::new(),
            artic_rate,
            phrase_amp,
            amp_transition: None,
            last_elapsed_tick: 0,
            flt: FloatingTick::new(false),
            ties: Vec::new(),
            tied: None,
            made: Vec::new(),
            // for super's member
            whole_tick: prm.whole_tick,
            destroy: false,
            origin: prm.origin,
            cut: None,
            next: NextTick::At(prm.origin),
        }))
    }
    pub fn get_noped(&self) -> bool {
        self.noped
    }
    pub fn set_keynote(&mut self, knt: u8) {
        // Phrase Loop の keynote を変更する
        self.keynote = knt;
    }
    pub fn set_artic_rate(&mut self, rate: i32) {
        self.artic_rate = rate;
    }
    pub fn set_phrase_amp(&mut self, amp: i16) {
        self.set_phrase_amp_immediate(amp);
    }
    pub fn get_phrase_amp(&self) -> i16 {
        self.phrase_amp
    }
    pub fn _get_whole_tick(&self) -> i32 {
        self.whole_tick
    }
    pub fn _get_last_elapsed_tick(&self) -> i32 {
        self.last_elapsed_tick
    }
    pub fn set_phrase_amp_immediate(&mut self, amp: i16) {
        self.phrase_amp = amp.clamp(-16, 16);
        self.amp_transition = None;
    }
    pub fn set_phrase_amp_until_tick(&mut self, target_amp: i16, end_tick: i32, crnt_: &CrntTick) {
        let target_amp = target_amp.clamp(-16, 16);
        let end_tick = end_tick.clamp(0, self.whole_tick);
        let crnt_tick = crnt_.tick_in_msr.clamp(0, self.whole_tick);

        if end_tick <= crnt_.tick_in_msr {
            self.set_phrase_amp_immediate(target_amp);
            return;
        }

        self.amp_transition = Some(AmpTransition {
            target_measure: crnt_.msr,
            start_tick: crnt_tick,
            end_tick,
            start_amp: self.phrase_amp,
            target_amp,
        });
    }
    fn apply_amp_transition(&mut self, crnt_: &CrntTick) {
        if let Some(trans) = self.amp_transition {
            let span = (trans.end_tick - trans.start_tick).max(1);
            let elapsed = crnt_.tick_in_msr.clamp(trans.start_tick, trans.end_tick);
            let progress = elapsed - trans.start_tick;
            let diff = trans.target_amp as i32 - trans.start_amp as i32;
            let amp = trans.start_amp as i32 + (diff * progress) / span;
            //let former_amp = self.phrase_amp;
            self.phrase_amp = (amp as i16).clamp(-16, 16);
            //if former_amp != self.phrase_amp {
            //    println!("|__ apply_amp_transition: new_amp: {}, elapsed_tick: {}", self.phrase_amp, crnt_.tick);
            //}

            if (crnt_.tick_in_msr >= trans.end_tick && trans.target_measure == crnt_.msr)
                || trans.target_measure < crnt_.msr
            {
                self.phrase_amp = trans.target_amp;
                self.amp_transition = None;
                //println!("|__ apply_amp_transition: transition completed, final_amp: {}, elapsed_tick: {}", self.phrase_amp, crnt_.tick);
            }
        }
    }
    fn generate_event(
        &mut self,
        crnt_: &CrntTick,
        estk: &mut ElapseStack,
        elapsed_tick: i32,
    ) -> i32 {
        let mut next_tick: i32;
        let mut trace: usize = self.play_counter;
        // ループの中で &mut self のメソッドを呼ぶので、phrase を一時的に取り出して参照で回す。
        // ループの中のメソッドは self.phrase を使わない。ループを抜けたら必ず戻す
        let phr = std::mem::take(&mut self.phrase);
        let max_ev = phr.len();

        loop {
            if max_ev <= trace {
                next_tick = END_OF_DATA; // means sequence finished
                break;
            }
            next_tick = phr[trace].tick() as i32;
            if next_tick <= elapsed_tick {
                match &phr[trace] {
                    PhrEvt::Note(ev) => {
                        if trace == 0 {
                            self.init_violin_part(estk);
                        }
                        let rt_tbl = self.get_root_tbl(estk, crnt_);
                        let input_note = if let NoteNum::Num(ntval) = ev.note {
                            ntval
                        } else {
                            0 // これはありえないが、念のため
                        };
                        let (trans_note, deb_txt) =
                            self.translate_note(rt_tbl, input_note, next_tick);
                        let nep = NoteEventPrm {
                            trace: trace * 10,
                            ev: ev.clone(), // NoteEvt はヒープを使わないので、コピーは軽い
                            ev_idx: trace,
                            note_idxs: vec![0],
                            trans_note,
                            deb_txt,
                        };
                        self.made.clear();
                        self.note_event(crnt_, estk, nep, None);
                    }
                    PhrEvt::NoteList(ev) => {
                        let rt_tbl = self.get_root_tbl(estk, crnt_);
                        self.note_on_at_the_same_time(crnt_, estk, (trace, ev), rt_tbl, next_tick);
                    }
                    PhrEvt::BrkPtn(ev) => {
                        self.set_broken(crnt_, ev.clone(), estk);
                    }
                    PhrEvt::ClsPtn(ev) => {
                        self.set_cluster(crnt_, ev.clone(), estk);
                        self.set_artic_rate(self.artic_rate);
                        self.set_phrase_amp(self.phrase_amp);
                    }
                    _ => (),
                }
            } else {
                break;
            }
            trace += 1;
        }
        self.phrase = phr;
        self.play_counter = trace;
        self.check_next_evt_and_set_floating(trace);
        next_tick
    }
    fn init_violin_part(&mut self, estk: &mut ElapseStack) {
        if self.inst_part == InstPart::Violin1 || self.inst_part == InstPart::Violin2 {
            // Violin Loop の場合、最初のイベントが呼ばれるタイミングで、フレーズ全体の音量を送る
            let ch = midi_ch(self.inst_part);
            estk.midi_out2(
                0xb0 + ch,
                0x0b,
                (64 + self.phrase_amp * 2).clamp(1, 127) as u8,
            );
        }
    }
    fn note_on_at_the_same_time(
        &mut self,
        crnt_: &CrntTick,
        estk: &mut ElapseStack,
        (ev_idx, ev): (usize, &NoteListEvt),
        rt_tbl: (i16, i16),
        next_tick: i32,
    ) {
        let mut same_time_stuck: Vec<(u8, String, Vec<usize>)> = Vec::new();
        for (idx, note) in ev.notes.iter().enumerate() {
            let input_note = if let NoteNum::Num(ntval) = note {
                ntval
            } else {
                continue; // これはありえないが、念のため
            };
            let (trans_note, deb_txt) = self.translate_note(rt_tbl, *input_note, next_tick);
            // 変換して同じ音になったら 1 つにする
            match same_time_stuck.iter_mut().find(|x| x.0 == trans_note) {
                Some(x) => x.2.push(idx),
                None => same_time_stuck.push((trans_note, deb_txt, vec![idx])),
            }
        }
        same_time_stuck.sort_by_key(|x| x.0); // 同タイミングの音をソート
        let ntabs = self.origin + self.next_tick_in_phrase;
        self.made.clear();
        for (i, nt) in same_time_stuck.into_iter().enumerate() {
            let arp = if ev.floating {
                (i as i32 * Self::EACH_DISPERSE) - FloatingTick::max_front_disperse()
            } else {
                0
            };
            // 同じ音になったものは、一番長いものの長さにする
            let org = nt.2.iter().map(|i| ev.lens[*i]).max_by_key(|l| l.dur);
            let nev_clone = NoteEvt::from_note_list(ev, nt.0, org.unwrap_or_default());
            let trace = self.play_counter * 10 + i;
            let nep = NoteEventPrm {
                trace,
                ev: nev_clone,
                ev_idx,
                note_idxs: nt.2,
                trans_note: nt.0,
                deb_txt: nt.1,
            };
            self.note_event(crnt_, estk, nep, Some(ntabs + arp));
        }
        // 次のイベント処理の準備
        self.flt.turnoff_floating();
    }
    fn get_root_tbl(&mut self, estk: &mut ElapseStack, crnt_: &CrntTick) -> (i16, i16) {
        // ルートとテーブルを取得する
        let (mut root, mut ctbl) = (NO_ROOT, NO_TABLE);
        if let Some(pt) = estk.part(self.id.pid) {
            let mut pt_borrowed = pt.borrow_mut();
            let cmp_med = pt_borrowed.get_cmps_med();
            (root, ctbl) = cmp_med.get_chord(crnt_);
        }
        (root, ctbl)
    }
    fn note_event(
        &mut self,
        crnt_: &CrntTick,
        estk: &mut ElapseStack,
        nep: NoteEventPrm,
        //  trace: usize,
        //  ev: NoteEvt, // ev: ['note', tick, duration, note, velocity]
        //  trans_note: u8,
        //  deb_txt: String,
        tk: Option<AbsTick>, // for Floating Tick
    ) {
        let mut crnt_ev = nep.ev;
        crnt_ev.note = NoteNum::Num(nep.trans_note);

        //  Generate Event Tick with Disperse
        let ntk = tk.unwrap_or(self.origin + self.next_tick_in_phrase);
        let evt_tick = self.flt.disperse_tick(ntk, estk.tg().get_bpm());

        //  Calculate Duration
        let org_dur = self.artic_dur(crnt_ev.dur as i32, crnt_ev.artic);
        crnt_ev.dur = org_dur as i16;
        let dur = self.tied_dur(nep.ev_idx, &nep.note_idxs).unwrap_or(org_dur);

        //  Generate Note Struct
        let nt = create_note(
            self.inst_part,
            nep.trace as u32, //  read pointer
            self.id.sid,      //  loop.sid -> note.pid
            NoteParam::new(
                &crnt_ev,
                nep.deb_txt + &deb_txt!(" / Pt:{} Lp:{}", self.id.pid, self.id.sid),
                (
                    self.keynote,
                    evt_tick,
                    crnt_.tick_for_onemsr,
                    self.inst_part,
                    false,
                ),
            ),
            self.phrase_amp,
        );
        if dur != org_dur {
            nt.borrow_mut().change_dur(dur);
        }
        estk.add_elapse(Rc::clone(&nt));
        self.made.push(MadeNote {
            ev_idx: nep.ev_idx,
            note_idxs: nep.note_idxs,
            dur,
            org_dur,
            note: nt,
        });
    }
    /// 音に付けた articulation。なければフレーズ全体のもの
    fn artic_of(&self, artic: i16) -> i32 {
        if artic != DEFAULT_ARTIC {
            artic as i32
        } else {
            self.artic_rate
        }
    }
    fn artic_dur(&self, dur: i32, artic: i16) -> i32 {
        dur * self.artic_of(artic) / DEFAULT_ARTIC as i32
    }
    /// タイで伸ばしたイベントの音なら、その音価
    fn tied_dur(&self, ev_idx: usize, note_idxs: &[usize]) -> Option<i32> {
        let tied = self.tied.as_ref().filter(|t| t.ev_idx == ev_idx)?;
        note_idxs
            .iter()
            .map(|i| self.artic_dur(tied.lens[*i].0, tied.lens[*i].1))
            .max()
    }
    /// 受け取ったタイで、最後のイベントの音ごとの長さを決める。
    /// 伸ばすのは、タイの始まりまで届いている音だけ。そこを越える音は、そこで終わるものとして数える
    fn tie_last_evt(&self) -> Option<TiedEvt> {
        let end = self.ties.first()?.0;
        let ev_idx = self.last_evt_before(end)?;
        let ev = &self.phrase[ev_idx];
        let mut lens: Vec<(i32, i16)>;
        let notes: Vec<NoteNum>;
        match ev {
            PhrEvt::Note(e) => {
                notes = vec![e.note];
                lens = vec![(e.dur as i32, e.artic)];
            }
            PhrEvt::NoteList(e) => {
                notes = e.notes.clone();
                lens = e.lens.iter().map(|l| (l.dur as i32, l.artic)).collect();
            }
            _ => return None, // Dynamic Pattern は伸ばさない
        }
        let start = self.origin + ev.tick() as i32;
        for (join, tie) in self.ties.iter() {
            for (note, len) in notes.iter().zip(lens.iter_mut()) {
                let NoteNum::Num(n) = note else { continue };
                if start + len.0 >= *join
                    && self.artic_of(len.1) >= DEFAULT_ARTIC as i32
                    && (tie.notes.is_empty() || tie.notes.contains(&(n % 12)))
                {
                    *len = (*join - start + tie.dur, tie.artic);
                }
            }
        }
        Some(TiedEvt { ev_idx, lens })
    }
    /// at より前の、最後の音のイベント
    fn last_evt_before(&self, at: AbsTick) -> Option<usize> {
        self.phrase
            .iter()
            .rposition(|e| !matches!(e, PhrEvt::Info(_)) && self.origin + (e.tick() as i32) < at)
    }
    fn translate_note(&mut self, rt_tbl: (i16, i16), ev_note: u8, next_tick: i32) -> (u8, String) {
        if rt_tbl.0 == NO_ROOT && rt_tbl.1 == NO_TABLE {
            return (ev_note, deb_txt!("no chord"));
        }
        let ctbl = rt_tbl.1;
        let trns_kind: &str; // デバッグ表示用
        let trans_note: u8;
        let root: i16 = get_note_from_root(rt_tbl.0);
        let (movable_scale, mut para_note) = txt2seq_cmps::is_movable_scale(ctbl, root);
        if movable_scale {
            if para_note > self.turnnote {
                para_note -= 12;
            }
            trans_note = translate_note_parascl(para_note, ctbl, ev_note);
            trns_kind = "para_sc:";
        } else {
            let option = self.specify_trans_option(next_tick, ev_note);
            match option {
                TrnsType::Para => {
                    let para_root = root - self.para_root_base;
                    let mut tgt_nt = ev_note as i16 + para_root;
                    if root > self.turnnote {
                        tgt_nt -= 12;
                    }
                    trans_note = translate_note_com(root, ctbl, tgt_nt as u8);
                    trns_kind = "para:";
                }
                TrnsType::Com => {
                    trans_note = translate_note_com(root, ctbl, ev_note);
                    trns_kind = "com:";
                }
                TrnsType::NoTrns => {
                    trans_note = ev_note;
                    trns_kind = "none:";
                }
                TrnsType::Arp(nt_diff) => {
                    trans_note = translate_note_arp2(root, ctbl, ev_note, nt_diff, self.last_note);
                    trns_kind = "arp:";
                }
            }
        }
        self.last_note = trans_note as i16;
        //crnt_ev[NOTE] = trans_note;
        (
            trans_note.clamp(0, 127),
            deb_txt!("{}{}-{}", trns_kind, root, ctbl),
        )
    }
    fn specify_trans_option(&self, next_tick: i32, note: u8) -> TrnsType {
        for anaone in self.analys.iter() {
            if let AnaEvt::Beat(b) = anaone
                && b.tick == next_tick as i16
                && b.note == NoteNum::Num(note)
            {
                return b.trns;
            }
        }
        TrnsType::Com
    }
    /// パターンのイベントの (小節番号, その小節の頭, その小節の長さ) を出し、ev.tick を小節内の tick にする。
    /// pattern は１小節内で完結する（小節の残りがパターンの長さより短ければ、小節の終わりで打ち切る）
    fn ptn_msr(&self, ev_tick: &mut i16, mm: &MeterMap) -> (i32, AbsTick, i32) {
        let (msr, tick_in_msr) = mm.to_msr_tick(self.origin + *ev_tick as i32);
        *ev_tick = tick_in_msr as i16;
        let top = mm.msr_top(msr);
        (msr, top, mm.msr_top(msr + 1) - top)
    }
    fn set_broken(&mut self, crnt_: &CrntTick, mut ev: BrkPatternEvt, estk: &mut ElapseStack) {
        let tk = self.ptn_msr(&mut ev.tick, estk.tg().meter_map());
        let ptn: Rc<RefCell<dyn Elapse>> = BrokenPattern::new(
            crnt_.msr as u32, //  小節番号
            self.id.sid,      //  loop.sid -> note.pid
            self.id.pid,      //  part
            self.keynote,
            self.inst_part,
            tk,
            (ev, &self.analys, self.artic_rate, self.phrase_amp),
        );
        estk.add_elapse(Rc::clone(&ptn));
    }
    fn set_cluster(&mut self, crnt_: &CrntTick, mut ev: ClsPatternEvt, estk: &mut ElapseStack) {
        let tk = self.ptn_msr(&mut ev.tick, estk.tg().meter_map());
        let ptn: Rc<RefCell<dyn Elapse>> = ClusterPattern::new(
            crnt_.msr as u32, //  read pointer
            self.id.sid,      //  loop.sid -> note.pid
            self.id.pid,      //  part
            self.keynote,
            self.inst_part,
            (tk, *self.flt.just_crnt()),
            (ev, &self.analys, self.artic_rate, self.phrase_amp),
        );
        estk.add_elapse(Rc::clone(&ptn));
    }
    fn check_next_evt_and_set_floating(&mut self, next_idx: usize) {
        self.flt.turnoff_floating();
        if next_idx >= self.phrase.len() {
            return; //  次のイベントがない場合は、何もしない
        }
        match &self.phrase[next_idx] {
            PhrEvt::NoteList(ev) => {
                if ev.floating {
                    self.flt.turnon_floating();
                }
            }
            PhrEvt::ClsPtn(ev) if ev.arpeggio > 0 => {
                self.flt.turnon_floating();
            }
            _ => (),
        }
    }
}
//*******************************************************************
//          Phrase Loop Trait Implementation
//          Elapse Trait
//*******************************************************************
impl Elapse for PhraseLoop {
    /// id を得る
    fn id(&self) -> ElapseId {
        self.id
    }
    /// priority を得る
    fn prio(&self) -> ElapsePriority {
        self.priority
    }
    /// 次に呼ばれる時点を返す
    fn next(&self) -> (NextTick, bool) {
        (self.next, false)
    }
    fn start(&mut self, _at: AbsTick) {} // User による start/play 時にコールされる
    /// User による stop 時にコールされる
    fn stop(&mut self, _estk: &mut ElapseStack) {
        self.set_destroy();
    }
    /// 再生データを消去
    fn clear(&mut self, _estk: &mut ElapseStack) {
        self.phrase = Vec::new();
        self.analys = Vec::new();
        self.play_counter = 0;
        self.next_tick_in_phrase = 0;
        self.last_note = INVALID as i16;
        self.same_time_stuck = Vec::new();
        self.amp_transition = None;
        self.last_elapsed_tick = 0;
        self.destroy = false;
        self.next = NextTick::At(AbsTick::new(0));
    }
    fn rcv_sp(&mut self, _msg: ElapseMsg, _msg_data: u8) {}
    /// 自クラスが役割を終えた時に True を返す
    fn destroy_me(&self) -> bool {
        self.destroy()
    }
    /// 再生 msr/tick に達したらコールされる
    fn process(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack) {
        if self.destroy {
            return;
        }

        // crnt_ を記譜上の小節数に変換し、その後 elapsed_tick を計算する
        let ntcrnt_ = self.flt.convert_to_notational(crnt_);

        let elapsed_tick = ntcrnt_.tick - self.origin;
        self.last_elapsed_tick = elapsed_tick.clamp(0, self.whole_tick);
        self.apply_amp_transition(crnt_);
        let cut = self.cut.is_some_and(|c| ntcrnt_.tick >= c);
        if elapsed_tick > self.whole_tick || cut {
            self.next = NextTick::Finished;
            self.destroy = true;
        } else if elapsed_tick >= self.next_tick_in_phrase {
            let next_tick = self.generate_event(&ntcrnt_, estk, elapsed_tick);
            self.next_tick_in_phrase = next_tick;
            if next_tick == END_OF_DATA {
                self.next = NextTick::Finished;
                self.destroy = true;
            } else {
                let abs = self.origin + self.next_tick_in_phrase;
                let (msr, tick) = estk.tg().meter_map().to_msr_tick(abs);
                let mt = CrntTick {
                    tick: abs,
                    msr,
                    tick_in_msr: tick,
                    tick_for_onemsr: ntcrnt_.tick_for_onemsr,
                    ..Default::default()
                };
                // FloatingTick を使って、次に呼ばれる実際の時点を計算する
                // FloatingTick の変換結果が None の場合は、記譜上の時点をそのまま使用
                let real = self.flt.convert_to_real(&mt).unwrap_or(mt.tick);
                self.next = NextTick::At(real);
            }
        }
    }
}
//*******************************************************************
//          Phrase Loop の外から使う操作
//*******************************************************************
impl PhraseLoop {
    pub fn destroy(&self) -> bool {
        self.destroy
    }
    pub fn set_destroy(&mut self) {
        self.next = NextTick::Finished;
        self.destroy = true;
    }
    /// 記譜上の tick が at に達したら、そこからあとのイベントを鳴らさずに終わる
    pub fn cut_at(&mut self, at: AbsTick) {
        self.cut = Some(self.cut.map_or(at, |c| c.min(at)));
    }
    /// at より前に、音のイベントがあるか
    pub fn has_evt_before(&self, at: AbsTick) -> bool {
        self.last_evt_before(at).is_some()
    }
    /// 次に join から始まるフレーズの、先頭のタイを受け取り、最後の音を伸ばす。
    /// 前に受け取った、join かそれより後のタイは取り消す（ties が空なら、取り消すだけ）
    pub fn set_ties(&mut self, join: AbsTick, ties: &[HeadTie]) {
        self.ties.retain(|(at, _)| *at < join);
        let mut at = join;
        for tie in ties {
            self.ties.push((at, tie.clone()));
            at = at + tie.dur;
        }
        self.tied = self.tie_last_evt();
        // もう作った音には、新しい長さを渡す
        let mut made = std::mem::take(&mut self.made);
        for m in made.iter_mut() {
            let dur = self.tied_dur(m.ev_idx, &m.note_idxs).unwrap_or(m.org_dur);
            if dur != m.dur {
                m.dur = dur;
                m.note.borrow_mut().change_dur(dur);
            }
        }
        self.made = made;
    }
    /// まだ鳴らしていない最初のイベントの、データの頭からの tick
    pub fn next_tick_in_phrase(&self) -> i32 {
        self.next_tick_in_phrase
    }
    /// Loopの途中から再生する。elapsed_tick: データの頭からの経過 tick
    pub fn set_forward(&mut self, elapsed_tick: i32) {
        let mut next_tick: i32;
        let mut trace: usize = self.play_counter;
        let max_ev = self.phrase.len();
        loop {
            if max_ev <= trace {
                next_tick = END_OF_DATA; // means sequence finished
                break;
            }
            next_tick = self.phrase[trace].tick() as i32;
            if next_tick >= elapsed_tick {
                break;
            }
            trace += 1;
        }
        self.play_counter = trace;
        self.next_tick_in_phrase = next_tick;
        self.last_elapsed_tick = elapsed_tick.clamp(0, self.whole_tick);
        if next_tick == END_OF_DATA {
            self.set_destroy();
        } else {
            self.next = NextTick::At(self.origin + next_tick);
        }
        #[cfg(feature = "verbose")]
        println!("### Forwarded to: {}", next_tick);
    }
}
