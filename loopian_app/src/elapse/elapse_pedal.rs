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
use crate::elapse_loop::floating_tick::*;

//*******************************************************************
//          Damper Event Struct
//*******************************************************************
pub struct Damper {
    id: ElapseId,
    priority: u32,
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
    fn prio(&self) -> u32 {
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
//          Pedal Loop Struct
//*******************************************************************
pub struct PedalLoop {
    id: ElapseId,
    priority: u32,
    during_play: bool,

    // Pedal Message を受けた場合
    damper_msg: Vec<PedalEvt>,
    tick_for_onemsr: i32, // ループを始めたときの拍子。ループの中の位置はこれで数える
    tick_for_onebeat: i32, // 同上
    play_counter: usize,
    next_tick_in_phrase: i32,
    flt: FloatingTick, //  FloatingTick を保持する

    // for super's member
    whole_tick: i32,
    destroy: bool,
    origin: AbsTick, //   フレーズの tick 0 の絶対 tick（ループを始めた小節の頭）
    next: NextTick,  //   次に呼ばれる時点
}
impl PedalLoop {
    pub fn new(sid: u32, pid: u32, msg: &PhrData) -> Self {
        let damper_msg = msg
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
        Self {
            id: ElapseId {
                pid,
                sid,
                elps_type: ElapseType::TpPedalLoop,
            },
            priority: PRI_PHR_LOOP,
            during_play: false,
            damper_msg,
            tick_for_onemsr: 0,
            tick_for_onebeat: 0,
            play_counter: 0,
            next_tick_in_phrase: 0,
            flt: FloatingTick::new(false),
            whole_tick: msg.whole_tick as i32,
            destroy: false,
            origin: AbsTick::new(0),
            next: NextTick::At(AbsTick::new(0)),
        }
    }
    fn play_damper_msg(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack) {
        if self.destroy {
            return;
        }

        // crnt_ を記譜上の時点に変換し、その後 elapsed_tick を計算する
        let ntcrnt_ = self.flt.convert_to_notational(crnt_);

        let elapsed_tick = ntcrnt_.tick - self.origin;
        if elapsed_tick > self.whole_tick {
            self.next = NextTick::Finished;
            self.destroy = true;
        } else if elapsed_tick >= self.next_tick_in_phrase {
            let next_tick = self.generate_damper_event(estk);
            self.next_tick_in_phrase = next_tick;
            if next_tick == END_OF_DATA {
                self.next = NextTick::Finished;
                self.destroy = true;
            } else {
                let tick = self.origin + self.next_tick_in_phrase;
                let (msr, tick_in_msr) = estk.tg().meter_map().to_msr_tick(tick);
                let mt = CrntTick {
                    tick,
                    msr,
                    tick_in_msr,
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
    fn generate_damper_event(&mut self, estk: &mut ElapseStack) -> i32 {
        let evt = &self.damper_msg[self.play_counter];
        let val = Self::convert_pos_to_value(evt.position);
        let at = self.origin + self.evt_pos(evt) + self.offset_in_beat(evt);
        let dmpr: Rc<RefCell<dyn Elapse>> = Damper::new(
            self.play_counter as u32, //  msr&read pointer
            self.id.sid,              //  pedal_loop.sid -> damper.pid
            val,                      //&evt[trace],
            at,
        );
        estk.add_elapse(Rc::clone(&dmpr));

        self.play_counter += 1;
        if self.play_counter < self.damper_msg.len() {
            let evt = &self.damper_msg[self.play_counter];
            self.evt_pos(evt)
        } else {
            END_OF_DATA
        }
    }
    /// イベントの拍の頭の、フレーズ内の tick
    fn evt_pos(&self, evt: &PedalEvt) -> i32 {
        evt.msr as i32 * self.tick_for_onemsr + evt.beat as i32 * self.tick_for_onebeat
    }
    /// 拍の頭から、実際にペダルを動かす時点まで（拍の頭の少し後、または拍の終わりの少し前）
    fn offset_in_beat(&self, evt: &PedalEvt) -> i32 {
        if evt.front {
            30
        } else {
            self.tick_for_onebeat - 30
        }
    }
    /// Pedal Part に PhrData メッセージを受信する
    /*pub fn rcv_phr_msg(&mut self, msg: PhrData, _crnt_: &CrntTick, _estk_: &mut ElapseStack) {
        let evts = msg.evts;
        let mut damper_flag: bool = false;
        let mut sostenuto_flag: bool = false;
        let mut shift_flag: bool = false;
        for e in evts {
            match e {
                PhrEvt::Damper(p) => {
                    if !damper_flag {
                        self.damper_msg.clear();
                        damper_flag = true;
                    }
                    self.damper_msg.push(p);
                }
                PhrEvt::Sostenuto(_p) => {
                    if !sostenuto_flag {
                        sostenuto_flag = true;
                    }
                }
                PhrEvt::Shift(_p) => {
                    if !shift_flag {
                        shift_flag = true;
                    }
                }
                _ => {
                    // ignore other events
                }
            }
        }
        if damper_flag {
            // Damper 再生の初期化
            println!("PedalPart: Damper PhrData received, {:?}", self.damper_msg);
        }
    }*/
    fn convert_pos_to_value(pos: PedalPos) -> u8 {
        match pos {
            PedalPos::NoEvt => 0,
            PedalPos::Off => 0,
            PedalPos::Half => 64,
            PedalPos::Full => 127,
        }
    }
}
impl Elapse for PedalLoop {
    fn id(&self) -> ElapseId {
        self.id
    } // id を得る
    fn prio(&self) -> u32 {
        self.priority
    } // priority を得る
    fn next(&self) -> (NextTick, bool) {
        // 次に呼ばれる時点を返す
        (self.next, false)
    }
    fn start(&mut self, _at: AbsTick) {
        // User による start/play 時にコールされる
        // stop で消えるので、ここに来るのは fermata 明けの resume だけ。
        // PedalPart が鳴らし始める小節の頭から新しいループを始めるので、このループは終える
        self.next = NextTick::Finished;
        self.destroy = true;
    }
    fn stop(&mut self, _estk: &mut ElapseStack) {
        // User による stop 時にコールされる
        self.during_play = false;
        self.destroy = true;
    }
    /// 再生データを消去
    fn clear(&mut self, _estk: &mut ElapseStack) {
        self.damper_msg = Vec::new();
        self.next = NextTick::At(AbsTick::new(0));
    }
    fn process(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack) {
        // Damper PhrData メッセージがある場合の処理
        if self.play_counter == 0 {
            (self.tick_for_onemsr, self.tick_for_onebeat) = estk.tg().get_beat_tick();
            self.origin = estk.tg().meter_map().msr_top(crnt_.msr);
        }
        self.play_damper_msg(crnt_, estk);
    }
    fn rcv_sp(&mut self, _msg: ElapseMsg, _msg_data: u8) {}
    fn destroy_me(&self) -> bool {
        // 自クラスが役割を終えた時に True を返す
        self.destroy
    }
}

//*******************************************************************
//          Pedal Part Struct
//*******************************************************************
pub struct PedalPart {
    id: ElapseId,
    priority: u32,
    during_play: bool,
    start_flag: bool,     // start 直後（開始ののりしろの間）の process で何もしない
    begin_at_start: bool, // 鳴らし始める小節の頭で、ループを始める
    pedal_type: PedalType,
    position: i16,
    pedal_msg: Option<PhrData>,
    pedal_loop: Option<Rc<RefCell<PedalLoop>>>,
    elapsed_tick: i32,
    loop_whole_tick: i32,
    do_loop: bool,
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
            elapsed_tick: 0,
            loop_whole_tick: 0,
            do_loop: false,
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
    /// 返り値: (Damper Event List, 次の Tick)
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
    /// Pedal Part に PhrData メッセージを受信する
    pub fn rcv_phr_msg(&mut self, msg: PhrData, _crnt_: &CrntTick, _estk: &mut ElapseStack) {
        if msg.evts.is_empty() {
            self.pedal_msg = None;
        } else {
            self.pedal_msg = Some(msg);
        }
    }
    fn begin_new_loop(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack, msg: &PhrData) {
        let ploop = Rc::new(RefCell::new(PedalLoop::new(
            crnt_.msr as u32,
            self.id.sid,
            msg,
        )));
        self.pedal_loop = Some(Rc::clone(&ploop));
        estk.add_elapse(ploop);
        self.loop_whole_tick = msg.whole_tick as i32;
        self.do_loop = msg.loop_mode != LoopMode::Once;
        if self.pedal_msg.is_none() {
            self.elapsed_tick = 0; // 次の小節から再生
        }
        self.elapsed_tick = 0;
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
    fn prio(&self) -> u32 {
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
        // midi damper off
        estk.midi_out(0xb0, 0x40, 0);
    }
    /// 再生データを消去
    fn clear(&mut self, _estk: &mut ElapseStack) {
        self.next = NextTick::At(AbsTick::new(0));
    }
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
        if let Some(pmsg) = &self.pedal_msg {
            if self.loop_whole_tick != 0 {
                self.elapsed_tick += crnt_.tick_for_onemsr;
            }
            if self.elapsed_tick >= self.loop_whole_tick && crnt_.msr >= 1
                || self.sync
                || begin_at_start
            {
                // Loop 開始
                let pmsg_clone = pmsg.clone();
                self.begin_new_loop(crnt_, estk, &pmsg_clone);
                if self.do_loop {
                    self.elapsed_tick = 0;
                } else {
                    self.pedal_msg = None; // 1回限りの再生
                }
                self.sync = false;
            }
        } else if self.pedal_type == PedalType::Damper {
            // Damper Event を生成
            self.gen_damper_events_in_msr(crnt_, estk);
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
