//  Created by Hasebe Masahiko on 2025/06/21
//  Copyright (c) 2025 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use std::cell::RefCell;
use std::rc::Rc;

use super::note_translation::*;
use crate::cmd::{txt2seq_cmps, txt2seq_cmps::*};
use crate::common::lpnlib::*;
use crate::elapse::elapse_base::*;
use crate::elapse::elapse_note::*;
use crate::elapse::meter_map::AbsTick;
use crate::elapse::stack_elapse::ElapseStack;
use crate::elapse::tickgen::CrntTick;
use crate::elapse_loop::floating_tick::FloatingTick;

//*******************************************************************
//          Dynamic Pattern Struct
//*******************************************************************
pub struct ClusterPattern {
    id: ElapseId,
    priority: ElapsePriority,

    ptn_min_nt: i16,
    ptn_amp: Amp,
    ptn_each_dur: i32,
    ptn_max_vce: i32,
    arpeggio: bool,

    part: u32,
    keynote: u8,
    inst_part: InstPart,
    play_counter: usize,
    last_note: i16,
    para: bool,
    artic_rate: i32,
    phrase_amp: i16,
    flt: FloatingTick,       //   FloatingTick を保持する
    notational_msr: i32,     //   記譜上の小節番号
    notational_top: AbsTick, //   記譜上の小節の頭
    notational_tick: i32,    //   次に和音を鳴らす、記譜上の小節内の Tick 数
    end_tick: i32, //   パターンの終わりの小節内の Tick 数（パターンの終わりと小節の終わりの早いほう）
    tick_for_onemsr: i32, //   パターンを鳴らす小節の長さ

    // for super's member
    destroy: bool,
    _first_msr_num: i32,
    next: NextTick, //   次に呼ばれる時点
}
impl ClusterPattern {
    const EACH_DISPERSE: i32 = 60; // Tick の散らし幅の単位

    pub fn new(
        sid: u32,
        pid: u32,
        part: u32, // loop pid
        keynote: u8,
        inst_part: InstPart,
        ((nt_msr, nt_top, msr_len), real): ((i32, AbsTick, i32), CrntTick), // ((notational_msr, その小節の頭, その小節の長さ), 現実の現在)
        (ptn, ana, artic_rate, phrase_amp): (ClsPatternEvt, &[AnaEvt], i32, i16),
        //        ptn: ClsPatternEvt,
        //        ana: &[AnaEvt],
        //        artic_rate: i32,
        //        phrase_amp: i16,
    ) -> Rc<RefCell<Self>> {
        let para = get_para(ana);
        //let artic_rate = get_artic_rate(&ana, true);
        //let phrase_amp = get_amp(&ana);

        //   FloatingTick を生成する
        let floating = ptn.arpeggio > 0;
        let mut flt = FloatingTick::new(floating);
        let tick_for_onemsr = msr_len;
        // 今（現実）を、記譜上のパターンの頭にあてる
        let ptn_tick = ptn.tick as i32;
        flt.set_crnt(
            &real,
            &CrntTick {
                tick: nt_top + ptn_tick,
                msr: nt_msr,
                tick_in_msr: ptn_tick,
                tick_for_onemsr,
                ..Default::default()
            },
        );

        #[cfg(feature = "verbose")]
        println!("New ClsPtn: para:{para}");
        // new Dynamic Pattern
        Rc::new(RefCell::new(Self {
            id: ElapseId {
                pid,
                sid,
                elps_type: ElapseType::TpClusterPattern,
            },
            priority: PRI_DYNPTN,
            ptn_min_nt: ptn.lowest,
            ptn_amp: ptn.amp,
            ptn_each_dur: if ptn.each_dur == ENOUGH {
                tick_for_onemsr // tick_for_onemsr をそのまま使う
            } else {
                ptn.each_dur as i32
            },
            ptn_max_vce: ptn.max_count as i32,
            arpeggio: floating,
            part,
            keynote,
            inst_part,
            play_counter: 0,
            last_note: INVALID as i16,
            para,
            artic_rate,
            phrase_amp,
            flt,
            notational_msr: nt_msr,
            notational_top: nt_top,
            notational_tick: ptn_tick,
            end_tick: (ptn_tick + ptn.dur as i32).min(msr_len),
            tick_for_onemsr,

            // for super's member
            destroy: false,
            _first_msr_num: nt_msr,
            next: NextTick::At(real.tick),
        }))
    }
    fn generate_event(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack) -> i32 {
        if let Some(pt) = estk.part(self.part) {
            let mut pt_borrowed = pt.borrow_mut();
            let cmp_med = pt_borrowed.get_cmps_med();
            // 和音情報を読み込む
            let (rt, tbl) = cmp_med.get_chord(crnt_);
            let root = get_note_from_root(rt);
            if tbl != NO_TABLE {
                #[cfg(feature = "verbose")]
                println!("ClusterPattern: root-{root}, table-{tbl}");
                let tblptr_cow = self.gen_each_note(crnt_, estk, tbl);
                let tblptr: &[i16] = tblptr_cow.as_ref();
                let ntlist = self.gen_cluster_list(root, tblptr);
                self.play_cluster(estk, &ntlist);
            }
            self.play_counter += 1;
            self.recalc_next_tick(crnt_)
        } else {
            END_OF_DATA
        }
    }
    fn gen_each_note(
        &mut self,
        crnt_: &CrntTick,
        estk: &mut ElapseStack,
        tbl: i16,
    ) -> std::borrow::Cow<'static, [i16]> {
        let (tblptr_cow, _take_upper) = txt2seq_cmps::get_table(tbl as usize);
        self.ptn_amp.auto_amp = self.calc_dynamic_amp(
            crnt_.tick_for_onemsr,
            estk.get_bpm(),
            estk.tg().get_meter().1,
        );
        tblptr_cow
    }
    fn calc_dynamic_amp(&self, tick_for_onemsr: i32, bpm: i16, denomi: i32) -> i16 {
        let mut amp: i16 = 0;
        if denomi == 8 {
            if (tick_for_onemsr / (DEFAULT_TICK_FOR_QUARTER / 2)) % 3 == 0 {
                amp = calc_vel_for3_8(self.notational_tick as f32, bpm);
            }
        } else {
            // denomi == 4
            if tick_for_onemsr == TICK_4_4 as i32 {
                amp = calc_vel_for4(self.notational_tick as f32, bpm);
            } else if tick_for_onemsr == TICK_3_4 as i32 {
                amp = calc_vel_for3(self.notational_tick as f32, bpm);
            }
        }
        amp
    }
    fn gen_cluster_list(&mut self, root: i16, tblptr: &[i16]) -> Vec<i16> {
        // 最低ノートとpara設定から、各ノートのオクターブを算出
        let mut ntlist: Vec<i16> = Vec::new();
        for nt in tblptr {
            let mut note = *nt + DEFAULT_NOTE_NUMBER as i16;
            if self.para {
                while note < self.ptn_min_nt {
                    //展開
                    note += 12;
                }
                //並行移動
                note += root;
            } else {
                //並行移動
                note += root;
                while note < self.ptn_min_nt {
                    //最低音以下の音をオクターブアップ
                    note += 12;
                }
                while self.ptn_min_nt <= (note - 12) {
                    //最低音のすぐ上に降ろす
                    note -= 12;
                }
            }
            ntlist.push(note);
        }

        // 低い順に並べ、同時発音数を決定する
        ntlist.sort();

        let max_vce = self.ptn_max_vce as usize;
        match max_vce.cmp(&ntlist.len()) {
            std::cmp::Ordering::Less => {
                // 最大発音数を超える場合は、最大発音数までにする
                ntlist.truncate(max_vce);
            }
            std::cmp::Ordering::Greater => {
                // 最大発音数が少ない場合は、最大発音数までにする
                ntlist.push(ntlist[0] + 12);
            }
            std::cmp::Ordering::Equal => {}
        }
        ntlist
    }
    fn play_cluster(&mut self, estk: &mut ElapseStack, ntlist: &[i16]) {
        for (i, nt) in ntlist.iter().enumerate() {
            // 発音リストに従って、NoteOn イベントを生成
            let arp = if self.arpeggio {
                (i as i32 * Self::EACH_DISPERSE) - FloatingTick::max_front_disperse()
            } else {
                0
            };
            let at = self.notational_top + self.notational_tick + arp;
            self.gen_note_ev(estk, *nt, at);
        }
    }
    /// NoteOn イベントを生成
    fn gen_note_ev(&mut self, estk: &mut ElapseStack, note: i16, at: AbsTick) {
        let mut crnt_ev = NoteEvt {
            dur: self.ptn_each_dur as i16,
            note: NoteNum::Num(note as u8),
            amp: self.ptn_amp,
            ..NoteEvt::default()
        };

        //  Generate Note Struct
        if self.artic_rate != 100 {
            let old = crnt_ev.dur as i32;
            crnt_ev.dur = ((old * self.artic_rate) / 100) as i16;
        }

        //println!("  >>> NoteOn: {}, vel: {}, dur: {}", crnt_ev.note, crnt_ev.vel, crnt_ev.dur);
        let evt_tick = self.flt.disperse_tick(at, estk.tg().get_bpm());
        let nt = create_note(
            self.inst_part,
            self.play_counter as u32, //  read pointer
            self.id.sid,              //  loop.sid -> note.pid
            NoteParam::new(
                &crnt_ev,
                deb_txt!(" / Pt:{} Lp:{}", self.part, self.id.sid),
                (
                    self.keynote,
                    evt_tick,
                    self.tick_for_onemsr,
                    self.inst_part,
                    false,
                ),
            ),
            self.phrase_amp,
        );
        estk.add_elapse(Rc::clone(&nt));
    }
    fn recalc_next_tick(&mut self, _crnt_: &CrntTick) -> i32 {
        // 次の Tick を計算する。パターンの終わりか小節の終わりで打ち切る
        let next_tick = self.notational_tick + self.ptn_each_dur;
        if next_tick >= self.end_tick {
            END_OF_DATA
        } else {
            next_tick
        }
    }
}

//*******************************************************************
//          Elapse IF for Dynamic Pattern
//*******************************************************************
impl Elapse for ClusterPattern {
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
        self.next = NextTick::Finished;
        self.destroy = true;
    }
    /// 再生データを消去
    fn clear(&mut self, _estk: &mut ElapseStack) {
        self.play_counter = 0;
        self.last_note = INVALID as i16;
        self.next = NextTick::At(AbsTick::new(0));
    }
    fn rcv_sp(&mut self, _msg: ElapseMsg, _msg_data: u8) {}
    /// 自クラスが役割を終えた時に True を返す
    fn destroy_me(&self) -> bool {
        self.destroy
    }
    /// 再生 msr/tick に達したらコールされる
    fn process(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack) {
        if self.destroy {
            return;
        }

        // crnt_ を記譜上の小節数に変換し、その後 elapsed_tick を計算する
        let ntcrnt_ = self.flt.convert_to_notational(crnt_);

        if ntcrnt_.msr > self.notational_msr || ntcrnt_.tick_in_msr >= self.end_tick {
            self.next = NextTick::Finished;
            self.destroy = true;
        } else if ntcrnt_.tick_in_msr >= self.notational_tick {
            self.notational_tick = self.generate_event(&ntcrnt_, estk);
            if self.notational_tick == END_OF_DATA {
                self.next = NextTick::Finished;
                self.destroy = true;
            } else {
                let mt = CrntTick {
                    tick: self.notational_top + self.notational_tick,
                    msr: self.notational_msr,
                    tick_in_msr: self.notational_tick,
                    tick_for_onemsr: ntcrnt_.tick_for_onemsr,
                    ..Default::default()
                };
                // FloatingTick を使って、次に呼ばれる実際の時点を計算する
                let real = self.flt.convert_to_real(&mt).unwrap_or(mt.tick);
                self.next = NextTick::At(real);
            }
        }
    }
}
