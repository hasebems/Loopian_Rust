//  Created by Hasebe Masahiko on 2023/01/31
//  Copyright (c) 2023 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use rand;
use rand::prelude::Distribution;
use rand_distr::Normal;
use std::cell::RefCell;
use std::rc::Rc;

use super::stack_elapse::ElapseStack;
use super::tickgen::CrntTick;
use super::{elapse_base::*, stack_elapse};
use crate::common::lpnlib::*;
use crate::common::txt_common::*;

/// デバッグ表示用の文字列を作る。
/// 表示するのは verbose のときだけなので、それ以外では文字列を作らず、空の String（メモリを確保しない）を返す。
/// verbose でないときも format_args! で引数を参照し、未使用の警告が出ないようにする（format_args! は文字列を作らない）
macro_rules! deb_txt {
    ($($arg:tt)*) => {{
        #[cfg(feature = "verbose")]
        let txt = format!($($arg)*);
        #[cfg(not(feature = "verbose"))]
        let txt = {
            let _ = format_args!($($arg)*);
            String::new()
        };
        txt
    }};
}
pub(crate) use deb_txt;

//*******************************************************************
//          Note Event Struct
//*******************************************************************
pub struct NoteParam<'a> {
    ev: &'a NoteEvt,
    keynote: u8,
    _deb_txt: String,
    evt_tick: CrntTick, // イベントが発生する小節とTick {msr, tick_in_msr, tick_for_onemsr, None}
    inst_part: InstPart,
    flow: bool,
}
impl<'a> NoteParam<'a> {
    pub fn new(
        ev: &'a NoteEvt,
        _deb_txt: String,
        prmset: (u8, CrntTick, InstPart, bool), // (keynote,evt_tick,inst_part,flow)
    ) -> Self {
        Self {
            ev,
            keynote: prmset.0,
            _deb_txt,
            evt_tick: prmset.1,
            inst_part: prmset.2,
            flow: prmset.3,
        }
    }
}

//*******************************************************************
//          Note Struct
//*******************************************************************
pub trait Note: Elapse {
    fn note_on(&mut self, estk: &mut ElapseStack) -> bool;
    fn note_off(&mut self, estk: &mut ElapseStack);
    fn midi_out(&self, midi_ch: u8, estk: &mut ElapseStack, status: u8, num: u8, vel: u8);
    fn note_limit_available(num: u8, min_value: u8, max_value: u8) -> bool
    where
        Self: Sized,
    {
        (min_value..=max_value).contains(&num)
    }
}
//*******************************************************************
//          Note Type Marker
//  Piano と Violin の実装を変えるときは、下の PianoNoteType/ViolinNoteType に実装を追加する
//*******************************************************************
pub trait NoteType: Send + Sync {}

pub struct PianoNoteType;
impl NoteType for PianoNoteType {}

pub struct ViolinNoteType;
impl NoteType for ViolinNoteType {}

//*******************************************************************
//          Generic Note Struct
//*******************************************************************
pub struct GenericNote<T: NoteType> {
    id: ElapseId,
    priority: u32,

    note_num: u8,
    velocity: u8,
    duration: i32,
    keynote: u8,
    real_note: u8,
    noteon_started: bool,
    destroy: bool,
    flow: bool,
    next_msr: i32,
    next_tick: i32,
    tick_for_onemsr: i32,
    inst_part: InstPart,
    _deb_txt: String,
    _phantom: std::marker::PhantomData<T>,
}

impl<T: NoteType> GenericNote<T> {
    const MIN_AVILABLE_VELO: i32 = 30;

    pub fn new(
        sid: u32,
        pid: u32,
        prm: NoteParam,
        phrase_amp: i16, // phrase amplitude -16..0..+16
    ) -> Rc<RefCell<Self>> {
        //  Amp から velocity を計算
        let amp = prm.ev.amp;
        let mut velocity =
            EXP_TABLE[(phrase_amp + CENTER_EXP_INDEX).min(MAX_EXP_INDEX as i16 - 1) as usize];
        velocity += amp.note_amp as i32;
        if amp.auto_amp != 0 {
            velocity += amp.auto_amp as i32;
        }
        velocity = velocity.clamp(Self::MIN_AVILABLE_VELO, 127);
        let note_num = if let NoteNum::Num(ntval) = prm.ev.note {
            ntval
        } else {
            0 // これはありえないが、念のため
        };

        Rc::new(RefCell::new(Self {
            id: ElapseId {
                pid,
                sid,
                elps_type: ElapseType::TpNote,
            },
            priority: PRI_NOTE,
            note_num,
            velocity: velocity as u8,
            duration: prm.ev.dur as i32,
            keynote: prm.keynote,
            real_note: 0,
            noteon_started: false,
            destroy: false,
            flow: prm.flow,
            next_msr: prm.evt_tick.msr,
            next_tick: prm.evt_tick.tick_in_msr,
            tick_for_onemsr: prm.evt_tick.tick_for_onemsr,
            inst_part: prm.inst_part,
            _deb_txt: prm._deb_txt,
            _phantom: std::marker::PhantomData,
        }))
    }

    fn random_velocity(&self, input_vel: u8) -> u8 {
        let mut rng = rand::rng();
        // std_dev: 標準偏差
        let dist = Normal::<f64>::new(0.0, 3.0).unwrap();
        let diff = dist.sample(&mut rng) as i32;
        if input_vel as i32 + diff > 0 && input_vel as i32 + diff < 128 {
            (input_vel as i32 + diff) as u8
        } else {
            input_vel
        }
    }

    fn auto_duration(bpm: i16, meter: Meter, dur: i32) -> i32 {
        // 0.3 秒以内の音価なら、音価はそのまま
        // それ以上の音価なら、10%程度短くなる
        // bpm が 30 ～ 300 の範囲に収まるように調整(fermata のbpm=0に反応しない)
        let bpm = bpm.clamp(30, 300) as f32;
        let beat_per_sec = bpm / 60.0;
        let note_per_beat = (dur as f32) / (1920.0 / (meter.1 as f32));
        let sec = note_per_beat / beat_per_sec;
        let real_sec = if sec > 0.3 {
            sec - (sec * 0.1 - 0.03)
        } else {
            sec
        };
        (real_sec * bpm * 1920.0 / (60.0 * (meter.1 as f32))) as i32
    }

    fn timing_reached(&self, crnt_: &CrntTick) -> bool {
        if let Some(itk) = crnt_.imaginary_tick {
            (crnt_.msr == self.next_msr && itk >= self.next_tick) || (crnt_.msr > self.next_msr)
        } else {
            (crnt_.msr == self.next_msr && crnt_.tick_in_msr >= self.next_tick)
                || (crnt_.msr > self.next_msr)
        }
    }
}

impl<T: NoteType> Note for GenericNote<T> {
    fn note_on(&mut self, estk: &mut ElapseStack) -> bool {
        let num = self.note_num + self.keynote;
        let bpm = estk.tg().get_bpm();
        let meter = estk.tg().get_meter();
        if self.flow {
            self.duration = meter.0 * (self.tick_for_onemsr / meter.1); // 1小節分
        } else {
            self.duration = Self::auto_duration(bpm, meter, self.duration);
        }
        if Self::note_limit_available(num, MIN_NOTE_NUMBER, MAX_NOTE_NUMBER) {
            self.real_note = num;
            let vel = self.random_velocity(self.velocity);
            let midi_ch = midi_ch(self.inst_part);
            estk.inc_key_map(num, vel, midi_ch);
            self.midi_out(midi_ch, estk, 0x90, self.real_note, vel);

            #[cfg(feature = "verbose")]
            println!(
                "On: N{} V{} D{} Trns: {}, MIDI: {}",
                num, vel, self.duration, self._deb_txt, midi_ch
            );
            true
        } else {
            println!("NoteOn: => Note Limit Failed!! Num:{}", num);
            false
        }
    }

    fn note_off(&mut self, estk: &mut ElapseStack) {
        self.destroy = true;
        self.next_msr = FULL;
        // midi note off
        let midi_ch = midi_ch(self.inst_part);
        let snk = estk.dec_key_map(self.real_note, midi_ch);
        if snk == stack_elapse::SameKeyState::Last {
            self.midi_out(midi_ch, estk, 0x80, self.real_note, 0x40);

            #[cfg(feature = "verbose")]
            println!("Off: N{}, ", self.real_note);
        }
    }

    fn midi_out(&self, midi_ch: u8, estk: &mut ElapseStack, status: u8, num: u8, vel: u8) {
        if midi_ch == 0 {
            if self.flow {
                estk.midi_out_flow(status, num, vel);
            } else {
                estk.midi_out(status, num, vel);
            }
        } else if self.flow {
            estk.midi_out2_flow(status | midi_ch, num, vel);
        } else {
            estk.midi_out2(status | midi_ch, num, vel);
        }
    }
}

impl<T: NoteType> Elapse for GenericNote<T> {
    /// id を得る
    fn id(&self) -> ElapseId {
        self.id
    }
    /// priority を得る
    fn prio(&self) -> u32 {
        self.priority
    }
    /// 次に呼ばれる小節番号、Tick数を返す
    fn next(&self) -> (i32, i32, bool) {
        (self.next_msr, self.next_tick, true)
    }
    /// User による start/play 時にコールされる
    fn start(&mut self, _msr: i32) {}
    /// User による stop 時にコールされる
    fn stop(&mut self, estk: &mut ElapseStack) {
        if self.noteon_started {
            self.note_off(estk);
        }
    }
    /// 再生データを消去
    fn clear(&mut self, estk: &mut ElapseStack) {
        if self.noteon_started {
            self.note_off(estk);
        }
        self.destroy = true;
    }
    /// 再生処理 msr/tick に達したらコールされる
    fn process(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack) {
        if self.timing_reached(crnt_) {
            if !self.noteon_started {
                // midi note on
                self.noteon_started = self.note_on(estk);
                if !self.noteon_started {
                    // illegal
                    self.destroy = true;
                    self.next_msr = FULL;
                    return;
                }

                let tk = crnt_.tick_for_onemsr;
                let mut msrcnt = 0;
                let mut off_tick = self.next_tick + self.duration;
                while off_tick >= tk {
                    off_tick -= tk;
                    msrcnt += 1;
                }
                self.next_msr += msrcnt;
                self.next_tick = off_tick;
            } else {
                self.note_off(estk);
            }
        }
    }
    fn rcv_sp(&mut self, _msg: ElapseMsg, _msg_data: u8) {}
    fn destroy_me(&self) -> bool {
        self.destroy
    } // 自クラスが役割を終えた時に True を返す
}

//*******************************************************************
//          Type Aliases
//*******************************************************************
pub type PianoNote = GenericNote<PianoNoteType>;
pub type ViolinNote = GenericNote<ViolinNoteType>;

//*******************************************************************
//          Factory Function
//*******************************************************************
pub fn create_note(
    inst_part: InstPart,
    sid: u32,
    pid: u32,
    prm: NoteParam,
    phrase_amp: i16,
) -> Rc<RefCell<dyn Elapse>> {
    match inst_part {
        InstPart::Kbd | InstPart::Pedal => {
            PianoNote::new(sid, pid, prm, phrase_amp) as Rc<RefCell<dyn Elapse>>
        }
        InstPart::Violin1 | InstPart::Violin2 => {
            ViolinNote::new(sid, pid, prm, phrase_amp) as Rc<RefCell<dyn Elapse>>
        }
        InstPart::Flow => {
            // Flow の場合は Piano にデフォルト
            PianoNote::new(sid, pid, prm, phrase_amp) as Rc<RefCell<dyn Elapse>>
        }
    }
}
