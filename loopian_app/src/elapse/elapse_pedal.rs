//  Created by Hasebe Masahiko on 2025/09/28
//  Copyright (c) 2025 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use std::cell::RefCell;
use std::rc::Rc;

use super::elapse_base::*;
use super::meter_map::AbsTick;
use super::stack_elapse::ElapseStack;
use super::tickgen::CrntTick;
use crate::common::lpnlib::*;

//*******************************************************************
//          Damper Event Struct
//*******************************************************************
pub struct Damper {
    id: ElapseId,
    priority: ElapsePriority,
    position: u8,
    damper_started: bool,
    destroy: bool,
    next: NextTick,
}
impl Damper {
    pub fn new(sid: u32, pid: u32, position: u8, at: AbsTick) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            id: ElapseId {
                pid,
                sid,
                elps_type: ElapseType::TpNote,
            },
            priority: PRI_NOTE,
            position,
            damper_started: false,
            destroy: false,
            next: NextTick::At(at),
        }))
    }
    fn damper_off(&mut self, estk: &mut ElapseStack) {
        self.destroy = true;
        self.next = NextTick::Finished;
        // midi damper off
        let midi_ch = midi_ch(InstPart::Pedal);
        estk.midi_out(0xb0 + midi_ch, 0x40, 0);
        #[cfg(feature = "verbose")]
        println!("Damper-Off");
    }
    fn damper_evt(&mut self, estk: &mut ElapseStack) {
        self.destroy = true;
        self.next = NextTick::Finished;
        let pos = if self.position > 127 {
            127
        } else {
            self.position
        };
        let midi_ch = midi_ch(InstPart::Pedal);
        estk.midi_out(0xb0 + midi_ch, 0x40, pos);
        #[cfg(feature = "verbose")]
        println!("Damper-Event: {}", self.position);
    }
}
impl Elapse for Damper {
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
    /// User による start/play 時にコールされる
    fn start(&mut self, _at: AbsTick) {}
    /// User による stop 時にコールされる
    fn stop(&mut self, estk: &mut ElapseStack) {
        if self.damper_started {
            self.damper_off(estk);
        }
    }
    /// 再生データを消去
    fn clear(&mut self, estk: &mut ElapseStack) {
        if self.damper_started {
            self.damper_off(estk);
        }
        self.destroy = true;
    }
    /// 再生 msr/tick に達したらコールされる
    fn process(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack) {
        if matches!(self.next, NextTick::At(t) if crnt_.tick >= t) {
            self.damper_evt(estk);
        }
    }
    fn rcv_sp(&mut self, msg: ElapseMsg, _msg_data: u8) {
        let _ = msg;
    }
    fn destroy_me(&self) -> bool {
        self.destroy
    } // 自クラスが役割を終えた時に True を返す
}

//*******************************************************************
//          Pedal Loop Position Struct
//*******************************************************************
/// `D.[]` などで入力したペダルのループと、その中の今の位置。
/// 小節・拍で持ち、小節頭ごとに、その時の拍子で 1 小節分のイベントを作る
struct PedalLoopPos {
    evts: Vec<PedalEvt>,
    loop_msrs: i32,   // ループの小節数（拍子が変わっても変えない）
    msr_in_loop: i32, // 次に鳴らす、ループの中の小節
}
impl PedalLoopPos {
    fn new(msg: &PhrData) -> Self {
        let evts = msg
            .evts
            .iter()
            .filter_map(|e| {
                if let PhrEvt::Damper(p) = e {
                    Some(p.clone())
                } else {
                    None
                }
            })
            .collect();
        // whole_tick は、cmd が入力したときの拍子の小節の長さ（msr_tick）で数えている
        let loop_msrs = (msg.whole_tick as i32 / (msg.msr_tick as i32).max(1)).max(1);
        Self {
            evts,
            loop_msrs,
            msr_in_loop: 0,
        }
    }
    fn finished(&self) -> bool {
        self.msr_in_loop >= self.loop_msrs
    }
    /// 今の小節のイベントを (小節頭からの tick, ペダルの値) で返し、次の小節に進める。
    /// cmd は記号ごとにイベントを送るので、拍子に入らない拍の記号を捨ててから、
    /// ペダルの今の状態（state）と比べて、変わるものだけを出す。PEDAL_MSR_END（小節の終わりで離す）は最後の拍に置く。
    /// こうすると、記号を捨ててから展開したのと同じになり、`!` のない小節は必ず離して終わる
    fn take_msr(
        &mut self,
        tick_for_onebeat: i32,
        beat_num: i32,
        state: &mut PedalPos,
    ) -> Vec<(i32, u8)> {
        let msr = self.msr_in_loop as i16;
        self.msr_in_loop += 1;
        let mut ret = Vec::new();
        for evt in self.evts.iter().filter(|evt| evt.msr == msr) {
            let beat = if evt.beat == PEDAL_MSR_END {
                beat_num - 1
            } else {
                evt.beat as i32
            };
            if beat >= beat_num || evt.position == *state {
                continue;
            }
            *state = evt.position;
            // 拍の頭の少し後、または拍の終わりの少し前
            let ofs = if evt.front { 30 } else { tick_for_onebeat - 30 };
            ret.push((
                beat * tick_for_onebeat + ofs,
                Self::convert_pos_to_value(evt.position),
            ));
        }
        ret
    }
    fn convert_pos_to_value(pos: PedalPos) -> u8 {
        match pos {
            PedalPos::NoEvt => 0,
            PedalPos::Off => 0,
            PedalPos::Half => 64,
            PedalPos::Full => 127,
        }
    }
}

//*******************************************************************
//          Pedal Part Struct
//*******************************************************************
pub struct PedalPart {
    id: ElapseId,
    priority: ElapsePriority,
    during_play: bool,
    start_flag: bool,     // start 直後（開始ののりしろの間）の process で何もしない
    begin_at_start: bool, // 鳴らし始める小節の頭で、ループを始める
    pedal_type: PedalType,
    position: i16,
    pedal_msg: Option<PhrData>, // 次のループで鳴らすデータ（受け取った最新のもの）
    pedal_loop: Option<PedalLoopPos>, // 鳴らしているループ
    begin_msr: Option<i32>,     // pedal_msg のループを、この小節から始める（小節の予定）
    state: PedalPos,            // ループで最後に出したペダルの状態
    sync: bool,

    // for super's member
    next: NextTick, //   次に呼ばれる時点（小節頭）
}
impl PedalPart {
    pub fn new(num: u32) -> Rc<RefCell<PedalPart>> {
        let new_id = ElapseId {
            pid: 0,
            sid: num,
            elps_type: ElapseType::TpPedalPart,
        };
        let pedal_type = match num as usize {
            DAMPER_PART => PedalType::Damper,
            SOSTENUTO_PART => PedalType::Sostenuto,
            SHIFT_PART => PedalType::Shift,
            _ => PedalType::Damper,
        };
        Rc::new(RefCell::new(Self {
            id: new_id,
            priority: PRI_DMPR,
            during_play: false,
            start_flag: false,
            begin_at_start: false,
            pedal_type,
            position: 127,
            pedal_msg: None,
            pedal_loop: None,
            begin_msr: None,
            state: PedalPos::Off,
            sync: false,

            // for super's member
            next: NextTick::At(AbsTick::new(0)),
        }))
    }
    pub fn set_position(&mut self, pos: i16) {
        self.position = pos;
    }
    /// Damper Event を ElapseStack に追加する。tick は msr_top からの tick
    fn push_pedal_event(
        &mut self,
        estk: &mut ElapseStack,
        sid: u32,
        position: u8,
        (msr_top, tick): (AbsTick, i16),
    ) {
        let dmpr: Rc<RefCell<dyn Elapse>> = Damper::new(
            sid,         //  msr&read pointer
            self.id.sid, //  pedal part.sid -> damper.pid
            position,    //&evt[trace],
            msr_top + tick as i32,
        );
        estk.add_elapse(Rc::clone(&dmpr));
    }
    /// 1小節分の Damper Event を生成する。小節頭でコールされる
    fn gen_damper_events_in_msr(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack) {
        let (tick_for_onemsr, tick_for_onebeat) = estk.tg().get_beat_tick();
        let beat_num: usize = (tick_for_onemsr / tick_for_onebeat) as usize;

        // Damper PhrData メッセージが無い場合、各パートの Chord 情報から生成する
        let mut chord_map = vec![PedalPos::NoEvt; beat_num];
        if let Some(_fl) = estk.get_flow() {
            chord_map = PedalPart::merge_chord_map(crnt_, estk, FLOW_PART, chord_map, beat_num);
        }
        for i in 0..MAX_KBD_PART {
            if let Some(phr) = estk.get_phr(i) {
                if phr.borrow().get_noped() {
                    // 一パートでも noped 指定があれば
                    chord_map = vec![PedalPos::Off; beat_num];
                    break;
                } else {
                    chord_map = PedalPart::merge_chord_map(crnt_, estk, i, chord_map, beat_num);
                }
            } else {
                continue;
            }
        }
        self.gen_damper_event_from_chord_map(crnt_, estk, chord_map, tick_for_onebeat, beat_num);
    }
    /// 各パートのChord情報より、Damper 情報を beat にどんどん足していく
    fn merge_chord_map(
        crnt_: &CrntTick,
        estk: &mut ElapseStack,
        part_num: usize,
        mut chord_map: Vec<PedalPos>,
        beat_num: usize,
    ) -> Vec<PedalPos> {
        if let Some(pt) = estk.part(part_num as u32) {
            let mut pt_borrowed = pt.borrow_mut();
            let cmp_med = pt_borrowed.get_cmps_med();
            let ba = cmp_med.get_damper_ev_map(crnt_, beat_num);
            if ba.len() != chord_map.len() {
                // もし長さが違ったら、エラー
                println!(
                    "<<< part{}/beat{}: {}->{}",
                    part_num,
                    beat_num,
                    chord_map.len(),
                    ba.len()
                );
                panic!("DamperPart::merge_chord_map: length mismatch");
            }
            for (i, x) in chord_map.iter_mut().enumerate() {
                match *x {
                    // 新しいイベントのマージ方法
                    PedalPos::Full => {
                        continue; // すでに Full なら、変更しない
                    }
                    PedalPos::Half => {
                        if ba[i] == PedalPos::Full {
                            *x = PedalPos::Full; // Full が来たら、Full にする
                        }
                    }
                    PedalPos::Off => {
                        if ba[i] == PedalPos::Full || ba[i] == PedalPos::Half {
                            *x = ba[i]; // Full or Half が来たら、変更する
                        }
                    }
                    PedalPos::NoEvt => {
                        *x = ba[i];
                    }
                }
            }
        }
        chord_map
    }
    /// Damper Event を、chord map から生成する
    fn gen_damper_event_from_chord_map(
        &mut self,
        crnt_: &CrntTick,
        estk: &mut ElapseStack,
        chord_map: Vec<PedalPos>,
        tick_for_onebeat: i32,
        beat_num: usize,
    ) {
        // 今の小節の頭
        let msr = crnt_.msr as u32;
        let top = estk.tg().meter_map().msr_top(crnt_.msr);
        let mut keep: usize = beat_num;
        let mut idx = 0;
        const PDL_MARGIN_TICK: i32 = 60;
        for (j, k) in chord_map.iter().enumerate() {
            if *k == PedalPos::Full {
                if keep != beat_num {
                    let tick = ((keep as i32) * tick_for_onebeat + PDL_MARGIN_TICK) as i16;
                    self.push_pedal_event(estk, msr * 100 + idx, self.position as u8, (top, tick));
                    idx += 1;
                    self.push_pedal_event(
                        estk,
                        msr * 100 + idx,
                        0,
                        (
                            top,
                            tick + (((j - keep) as i32) * tick_for_onebeat - PDL_MARGIN_TICK)
                                as i16,
                        ),
                    );
                    idx += 1;
                }
                keep = j;
            }
        }
        if keep != beat_num {
            let tick = ((keep as i32) * tick_for_onebeat + PDL_MARGIN_TICK) as i16;
            self.push_pedal_event(estk, msr * 100 + idx, self.position as u8, (top, tick));
            idx += 1;
            self.push_pedal_event(
                estk,
                msr * 100 + idx,
                0,
                (
                    top,
                    tick + (((beat_num - keep) as i32) * tick_for_onebeat - PDL_MARGIN_TICK) as i16,
                ),
            );
        }
    }
    /// Pedal Part に PhrData メッセージを受信する。
    /// 鳴らしているループは、終わるまで続け、次のループから新しいデータにする。
    /// 小節の予定から送られたものは、鳴らしているループの途中でも、その小節の頭から新しいデータにする。
    /// 空のデータ（`D.[]`）なら、次の小節頭からループをやめる
    pub fn rcv_phr_msg(&mut self, msg: PhrData, _crnt_: &CrntTick, _estk: &mut ElapseStack) {
        self.begin_msr = match msg.start {
            PhrStart::Msr(msr) => Some(msr),
            _ => None,
        };
        if msg.evts.is_empty() {
            self.pedal_msg = None;
            self.pedal_loop = None;
        } else {
            self.pedal_msg = Some(msg);
        }
    }
    /// 小節頭で、鳴らしているループの今の小節のイベントを、今の拍子で作る
    fn gen_loop_events_in_msr(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack) {
        let (tick_for_onemsr, tick_for_onebeat) = estk.tg().get_beat_tick();
        let beat_num = tick_for_onemsr / tick_for_onebeat;
        let Some(ploop) = self.pedal_loop.as_mut() else {
            return;
        };
        let evts = ploop.take_msr(tick_for_onebeat, beat_num, &mut self.state);
        let top = estk.tg().meter_map().msr_top(crnt_.msr);
        for (idx, (tick, val)) in evts.into_iter().enumerate() {
            self.push_pedal_event(
                estk,
                crnt_.msr as u32 * 100 + idx as u32,
                val,
                (top, tick as i16),
            );
        }
    }
    /// sync command 発行時にコールされる
    pub fn set_sync(&mut self) {
        self.sync = true;
    }
}
impl Elapse for PedalPart {
    fn id(&self) -> ElapseId {
        self.id
    } // id を得る
    fn prio(&self) -> ElapsePriority {
        self.priority
    } // priority を得る
    fn next(&self) -> (NextTick, bool) {
        // 次に呼ばれる時点を返す
        (self.next, false)
    }
    fn start(&mut self, at: AbsTick) {
        // User による start/play 時にコールされる
        self.during_play = true;
        self.start_flag = true;
        self.next = NextTick::At(at);
    }
    fn stop(&mut self, estk: &mut ElapseStack) {
        // User による stop 時にコールされる
        self.during_play = false;
        self.state = PedalPos::Off;
        // midi damper off
        estk.midi_out(0xb0, 0x40, 0);
    }
    /// 再生データを消去
    fn clear(&mut self, _estk: &mut ElapseStack) {
        self.pedal_loop = None;
        self.next = NextTick::At(AbsTick::new(0));
    }
    /// 小節頭でコールされる
    fn process(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack) {
        let next_msr_top = estk.tg().meter_map().next_msr_top(crnt_.tick);
        if self.start_flag {
            // start 直後は、鳴らし始める小節の前（開始ののりしろの間）なので何もしない
            self.start_flag = false;
            self.begin_at_start = true;
            self.next = NextTick::At(next_msr_top);
            return;
        }
        let begin_at_start = std::mem::take(&mut self.begin_at_start);
        let sync = std::mem::take(&mut self.sync);
        // ループが終わったとき、sync のとき、鳴らし始める小節の頭で、新しいループを始める。
        // 前のループはそこでやめるので、二つのループが重ならない
        let begin_at_msr = self.begin_msr.is_some_and(|msr| msr <= crnt_.msr);
        if begin_at_msr {
            self.begin_msr = None;
        }
        if self.pedal_loop.as_ref().is_none_or(|l| l.finished())
            || sync
            || begin_at_start
            || begin_at_msr
        {
            self.pedal_loop = None;
            if let Some(pmsg) = &mut self.pedal_msg {
                let mut ploop = PedalLoopPos::new(pmsg);
                // 前の小節から始まっていたもの（鳴らし始める小節だけ）
                let past = match std::mem::take(&mut pmsg.start) {
                    PhrStart::Past { msr, .. } if begin_at_start => msr,
                    _ => 0,
                };
                if pmsg.do_loop {
                    ploop.msr_in_loop = past % ploop.loop_msrs;
                } else {
                    ploop.msr_in_loop = past;
                    self.pedal_msg = None; // 1回限りの再生
                }
                self.pedal_loop = Some(ploop).filter(|l| !l.finished());
            }
        }
        if self.pedal_loop.is_some() {
            self.gen_loop_events_in_msr(crnt_, estk);
        } else {
            // 自動の damper は小節ごとに離して終わるので、離した状態から数える
            self.state = PedalPos::Off;
            if self.pedal_type == PedalType::Damper {
                // Damper Event を生成
                self.gen_damper_events_in_msr(crnt_, estk);
            }
        }
        // 次の小節の先頭をセット
        self.next = NextTick::At(next_msr_top);
    }
    fn rcv_sp(&mut self, _msg: ElapseMsg, _msg_data: u8) {}
    fn destroy_me(&self) -> bool {
        // 自クラスが役割を終えた時に True を返す
        false
    }
}
