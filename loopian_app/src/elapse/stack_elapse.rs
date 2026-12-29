//  Created by Hasebe Masahiko on 2023/01/22.
//  Copyright (c) 2023 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::mpsc::TryRecvError;
use std::sync::mpsc::{Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};
use std::vec::Vec;

use super::elapse_base::*;
use super::elapse_flow::Flow;
use super::elapse_part::Part;
use super::elapse_pedal::PedalPart;
use super::elapse_queue::ElapseQueue;
use super::tickgen::{CrntTick, RitEnd, RitSpec, RitType, TempoPos, TickGen};
use crate::common::lpnlib::{ElpsMsg::*, *};
use crate::elapse_loop::elapse_loop_phr::PhraseLoop;
use crate::elapse_loop::phr_loop_mng::LOOP_MARGIN;
use crate::midi::midirx::MidiRxThread;
use crate::midi::miditx::MidiTx;

#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub enum SameKeyState {
    More,    //  まだある
    Last,    //  これが最後
    Nothing, //  もうない
}

//*******************************************************************
//          Elapse の登録と、次に呼ぶ予定
//*******************************************************************
/// elapse_vec に入れる Elapse。seq は入れた順の番号で、同じ時点・同じ優先度のときの順番になる
struct ElpsSlot {
    seq: u64,
    elps: Rc<RefCell<dyn Elapse>>,
}

//*******************************************************************
//          Elapse Stack Struct
//*******************************************************************
//  ElapseStack の責務
//  1. Elapse Object の生成と集約
//  2. Timing/Tempo の生成とtick管理
//  3. MIDI Out の生成と管理
pub struct ElapseStack {
    ui_hndr: mpsc::Sender<UiMsg>,
    rx_hndr: mpsc::Receiver<ElpsMsg>,
    tx_ctrl: mpsc::Sender<ElpsMsg>,
    mdx: MidiTx,

    crnt_time: Instant,
    last_crnt_tick: CrntTick,
    bpm_stock: i16,
    fine_stock: Option<FineType>,
    current_key: u8,

    during_play: bool,
    display_time: Instant,
    tg: TickGen,
    flac: u64,
    piano_part: Vec<Rc<RefCell<Part>>>, // Part Instance が繋がれた Vec
    pedal_part: Vec<Rc<RefCell<PedalPart>>>,
    violin_part: Vec<Rc<RefCell<Part>>>, // Violin Part Instance が繋がれた Vec
    elapse_vec: Vec<ElpsSlot>,           // dyn Elapse Instance が繋がれた Vec
    next_seq: u64,                       // 次に elapse_vec に入れる Elapse の seq
    queue: ElapseQueue,                  // 次に呼ぶ予定
    key_map: [[i32; (MAX_NOTE_NUMBER - MIN_NOTE_NUMBER + 1) as usize]; MAX_MIDI_CHANNELS],
    limit_for_deb: i32,
    part_ui_old: [bool; MAX_KBD_PART + MAX_VIOLIN_PART],
    direct_notes: Vec<DirectNote>, // 直接演奏で鳴らしている音
    #[cfg(test)]
    pub midi_log: Vec<(super::meter_map::AbsTick, u8, u8)>, // 出力した MIDI（時点, status, data1）
}
/// 直接演奏で鳴らしている音
/// Note Off は、Note On のときに送った音番号・ch で送る（あとで key が変わっても正しい音が止まる）
struct DirectNote {
    part: i16,
    note: u8,      // 受け取った音番号（key を足す前）
    real_note: u8, // 送った音番号
    midi_ch: u8,
}
//*******************************************************************
//          Public Method for Elapse Stack Struct
//*******************************************************************
fn gen_midirx_thread() -> (Receiver<ElpsMsg>, Sender<ElpsMsg>) {
    //  create new thread & channel
    let (txmsg, rxmsg) = mpsc::channel();
    let (txctrl, rxctrl) = mpsc::channel();
    thread::spawn(move || match MidiRxThread::new(txmsg) {
        Some(mut rx) => rx.run(rxctrl),
        None => {
            println!("MIDI Rx thread does't work")
        }
    });
    (rxmsg, txctrl)
}
impl ElapseStack {
    pub fn new(ui_hndr: mpsc::Sender<UiMsg>) -> Self {
        let (mdx, e) = MidiTx::connect();
        if let Some(err) = e {
            println!("{}", err);
        }
        Self::with_midi(ui_hndr, mdx, gen_midirx_thread())
    }
    /// MIDI につながないもの（テスト用）。出力は midi_log に残る
    #[cfg(test)]
    pub fn without_midi(ui_hndr: mpsc::Sender<UiMsg>) -> Self {
        let (txmsg, rxmsg) = mpsc::channel();
        let (txctrl, rxctrl) = mpsc::channel();
        // 相手がいなくなると送信がエラーになるので、終わりまで残す
        std::mem::forget((txmsg, rxctrl));
        Self::with_midi(ui_hndr, MidiTx::unconnected(), (rxmsg, txctrl))
    }
    fn with_midi(
        ui_hndr: mpsc::Sender<UiMsg>,
        mdx: MidiTx,
        (rx_hndr, tx_ctrl): (Receiver<ElpsMsg>, Sender<ElpsMsg>),
    ) -> Self {
        let mut piano_part = Vec::new();
        let mut pedal_part = Vec::new();
        let mut violin_part = Vec::new();
        let mut elapse_vec = Vec::new();

        // Keyboard Part
        for i in 0..MAX_KBD_PART {
            // 同じ Part を piano_part, elapse_vec 両方に繋げる
            let pt = Part::new(i as u32, None, InstPart::Kbd);
            piano_part.push(Rc::clone(&pt));
            elapse_vec.push(pt as Rc<RefCell<dyn Elapse>>);
        }

        // Flow Part
        let flow = Flow::new(0, FLOW_PART as u32, false);
        elapse_vec.push(flow.clone() as Rc<RefCell<dyn Elapse>>);
        let pt = Part::new(FLOW_PART as u32, Some(flow), InstPart::Flow);
        piano_part.push(Rc::clone(&pt));
        elapse_vec.push(pt as Rc<RefCell<dyn Elapse>>);

        // Pedal Part
        for i in DAMPER_PART..=SHIFT_PART {
            let ppt = PedalPart::new(i as u32);
            pedal_part.push(Rc::clone(&ppt));
            elapse_vec.push(ppt as Rc<RefCell<dyn Elapse>>);
        }

        // Violin Part
        let vpt = Part::new(VIOLIN1 as u32, None, InstPart::Violin1);
        violin_part.push(Rc::clone(&vpt));
        elapse_vec.push(vpt as Rc<RefCell<dyn Elapse>>);
        let vpt = Part::new(VIOLIN2 as u32, None, InstPart::Violin2);
        violin_part.push(Rc::clone(&vpt));
        elapse_vec.push(vpt as Rc<RefCell<dyn Elapse>>);

        // Flow Violin Part
        let flow_vn = Flow::new(0, FLOW_VN_PART as u32, false);
        elapse_vec.push(flow_vn.clone() as Rc<RefCell<dyn Elapse>>);
        let pt = Part::new(FLOW_VN_PART as u32, Some(flow_vn), InstPart::Flow);
        violin_part.push(Rc::clone(&pt));
        elapse_vec.push(pt as Rc<RefCell<dyn Elapse>>);

        let next_seq = elapse_vec.len() as u64;
        let elapse_vec = elapse_vec
            .into_iter()
            .enumerate()
            .map(|(i, elps)| ElpsSlot {
                seq: i as u64,
                elps,
            })
            .collect();
        Self {
            ui_hndr,
            rx_hndr,
            tx_ctrl,
            mdx,
            crnt_time: Instant::now(),
            last_crnt_tick: CrntTick::new(),
            bpm_stock: DEFAULT_BPM,
            fine_stock: None,
            current_key: 0,
            during_play: false,
            display_time: Instant::now(),
            tg: TickGen::new(RitType::Sigmoid),
            flac: 0,
            piano_part,
            pedal_part,
            violin_part,
            elapse_vec,
            next_seq,
            queue: ElapseQueue::new(),
            key_map: [[0; (MAX_NOTE_NUMBER - MIN_NOTE_NUMBER + 1) as usize]; MAX_MIDI_CHANNELS],
            limit_for_deb: 0,
            part_ui_old: [false; MAX_KBD_PART + MAX_VIOLIN_PART],
            direct_notes: Vec::new(),
            #[cfg(test)]
            midi_log: Vec::new(),
        }
    }
    pub fn add_elapse(&mut self, elps: Rc<RefCell<dyn Elapse>>) {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.schedule(seq, Rc::clone(&elps));
        self.elapse_vec.push(ElpsSlot { seq, elps });
    }
    pub fn _del_elapse(&mut self, search_id: ElapseId) {
        // 呼ぶとエラーが出る
        if let Some(remove_index) = self
            .elapse_vec
            .iter()
            .position(|x| x.elps.borrow().id() == search_id)
        {
            self.elapse_vec.remove(remove_index);
        }
    }
    pub fn part(&mut self, part_num: u32) -> Option<Rc<RefCell<Part>>> {
        let part_num = part_num as usize;
        match part_num {
            0..=FLOW_PART => {
                let part = Rc::clone(&self.piano_part[part_num]);
                Some(part)
            }
            VIOLIN1..=FLOW_VN_PART => {
                let part = Rc::clone(&self.violin_part[part_num - VIOLIN1]);
                Some(part)
            }
            _ => None,
        }
    }
    pub fn get_phr(&self, part_num: usize) -> Option<Rc<RefCell<PhraseLoop>>> {
        self.piano_part[part_num].borrow().get_phr().cloned()
    }
    pub fn get_flow(&self) -> Option<Rc<RefCell<Flow>>> {
        self.piano_part[FLOW_PART].borrow().get_flow()
    }
    pub fn tg(&self) -> &TickGen {
        &self.tg
    }
    pub fn inc_key_map(&mut self, key_num: u8, vel: u8, mch: u8) {
        self.key_map[mch as usize][(key_num - MIN_NOTE_NUMBER) as usize] += 1;
        self.send_msg_to_ui(UiMsg::NoteUi(NoteUiEv {
            key_num,
            vel,
            pt: mch,
        }));
    }
    pub fn dec_key_map(&mut self, key_num: u8, mch: u8) -> SameKeyState {
        let idx = (key_num - MIN_NOTE_NUMBER) as usize;
        match self.key_map[mch as usize][idx].cmp(&1) {
            Ordering::Greater => {
                self.key_map[mch as usize][idx] -= 1;
                SameKeyState::More
            }
            Ordering::Equal => {
                self.key_map[mch as usize][idx] = 0;
                SameKeyState::Last
            }
            Ordering::Less => SameKeyState::Nothing,
        }
    }
    pub fn midi_out(&mut self, status: u8, data1: u8, data2: u8) {
        #[cfg(test)]
        self.midi_log
            .push((self.tg.get_crnt_tick().tick, status, data1));
        self.mdx.midi_out(status, data1, data2, true, true);
    }
    pub fn midi_out2(&mut self, status: u8, data1: u8, data2: u8) {
        #[cfg(test)]
        self.midi_log
            .push((self.tg.get_crnt_tick().tick, status, data1));
        self.mdx.midi_out(status, data1, data2, false, true);
    }
    pub fn midi_out_flow(&mut self, status: u8, data1: u8, data2: u8) {
        self.mdx.midi_out(status, data1, data2, true, false);
    }
    pub fn midi_out2_flow(&mut self, status: u8, data1: u8, data2: u8) {
        self.mdx.midi_out(status, data1, data2, false, false);
    }
    pub fn midi_out_ext(&mut self, status: u8, data1: u8, data2: u8) {
        // DIN MIDI OUT
        self.mdx.midi_out_only_for_another(status, data1, data2);
        // IAC MIDI OUT
        //self.mdx.midi_out(status, data1, data2, true);
    }
    //*******************************************************************
    //      Periodic
    //*******************************************************************
    /// 何もないときに演奏スレッドが休む時間
    pub const MAX_WAIT: Duration = Duration::from_millis(1);
    /// 次のイベントまでがこの時間より短いときは休まない
    /// （1ms の sleep が実際には少し長くなること、elastic で tick と時間の関係がずれることへの余裕）
    const NO_WAIT_THRESHOLD_SEC: f64 = 0.003;

    /// 次に periodic() を呼ぶまで休んでよい時間を返す
    /// 再生中、次のイベント（Elapse Obj. の次のイベント、または次の拍頭）が近いときは休まない
    pub fn next_wait(&self) -> Duration {
        if !self.during_play {
            return Self::MAX_WAIT;
        }
        let crnt_ = self.tg.get_crnt_tick();
        if crnt_.imaginary_tick.is_some() {
            // fermata 中は tick と時間の関係が変わるため休まない
            return Duration::ZERO;
        }
        let tick_for_beat = self.tg.get_beat_tick().1;

        // 次の拍頭（拍頭・小節頭の処理があるため）
        let mut next = self.tg.meter_map().next_beat_top(crnt_.tick);
        // 各 Elapse Obj. の次のイベント（キューの先頭が一番早い）
        if let Some(t) = self.queue.earliest() {
            next = next.min(t);
        }
        let ticks_to_next = next - crnt_.tick;
        if ticks_to_next <= 0 {
            return Duration::ZERO; // すでに処理すべきイベントがある
        }

        // 現在のテンポで時間に換算する
        let bpm =
            self.tg.get_real_bpm().max(1) as f64 * self.tg.get_bpm_rate().max(1) as f64 / 100.0;
        let sec_to_next = ticks_to_next as f64 * 60.0 / (bpm * tick_for_beat as f64);
        if sec_to_next < Self::NO_WAIT_THRESHOLD_SEC {
            Duration::ZERO
        } else {
            Self::MAX_WAIT
        }
    }
    pub fn periodic(&mut self, msg: Result<ElpsMsg, TryRecvError>) -> bool {
        self.periodic_at(msg, Instant::now())
    }
    /// now: 今の時刻（テストでは模擬の時刻を渡す）
    pub fn periodic_at(&mut self, msg: Result<ElpsMsg, TryRecvError>, now: Instant) -> bool {
        self.crnt_time = now;

        // message 受信処理
        // 直接演奏は Elapse の予定を変えないので、入れ直さない
        let received = matches!(&msg, Ok(m) if !matches!(m, Direct(_)));
        if self.handle_msg(msg) {
            self.send_msg_to_rx(ElpsMsg::Ctrl(MsgCtrl::Quit));
            return true;
        }
        if received {
            // message で Elapse の予定が変わることがある（早まることもある）ので、入れ直す
            self.reschedule_all();
        }

        //  新tick計算
        let mut crnt_ = CrntTick::new();
        let mut beattop_ev: bool = false;
        if self.during_play {
            //  再生中ならば、現在の tick を更新
            let (mut msrtop, mut beattop, beatnum) = self.tg.gen_tick(self.crnt_time);
            if self.tg.in_start_margin() {
                // 開始ののりしろの間は、小節頭・拍頭の処理をしない（最初の小節頭は、鳴らし始める小節の頭）
                msrtop = false;
                beattop = false;
            }
            beattop_ev = beattop;
            crnt_ = self.tg.get_crnt_tick();
            self.last_crnt_tick = crnt_;
            // 小節先頭、Beat 先頭の処理
            if msrtop {
                if crnt_.msr > MAX_MEASURE {
                    self.stop();
                } else if let Some(fine_type) = self.fine_stock {
                    self.analyze_fine_msrtop(fine_type, &mut crnt_);
                } else {
                    self.measure_top(&mut crnt_);
                }
            }
            if beattop {
                self.send_msg_to_ui(UiMsg::NewBeat(beatnum));
                if let Some(FineType::WaitForBeat(beat)) = self.fine_stock
                    && beatnum == beat
                {
                    self.stop();
                    self.fine_stock = None;
                }
            }
        };

        //  for GUI
        self.update_gui();

        //　MIDI Rx処理
        if self.check_rcv_midi(&crnt_) {
            self.reschedule_all();
        }

        if self.during_play {
            //  Elapse の処理
            self.play_elapse(&crnt_);

            if beattop_ev {
                // Flow Part の和音を MIDI OUT する
                self.midi_chord_out(&crnt_); // process の後でコールしないとハングする
            }

            // remove ended obj
            self.destroy_finished_elps();
        }

        false
    }
    fn analyze_fine_msrtop(&mut self, fine_type: FineType, crnt_: &mut CrntTick) {
        match fine_type {
            FineType::NextBar | FineType::WaitFor2Bar => {
                self.stop();
                self.fine_stock = None;
            }
            FineType::Next2Bar => {
                self.fine_stock = Some(FineType::WaitFor2Bar);
                self.measure_top(crnt_);
            }
            FineType::NextNBar(remain) => {
                if remain <= 1 {
                    self.stop();
                    self.fine_stock = None;
                } else {
                    self.fine_stock = Some(FineType::NextNBar(remain - 1));
                    self.measure_top(crnt_);
                }
            }
            FineType::NextBeat(beat) => {
                self.fine_stock = Some(FineType::WaitForBeat(beat));
                self.measure_top(crnt_);
            }
            _ => {
                self.measure_top(crnt_);
            }
        }
    }
    fn measure_top(&mut self, crnt_: &mut CrntTick) {
        // デバッグ用表示
        println!(
            "<New measure! in stack_elapse> Msr: {} Max Debcnt: {}/{} Time: {:?}",
            crnt_.msr,
            self.limit_for_deb,
            self.elapse_vec.len(),
            self.tg.get_origin_time().elapsed()
        );
        #[cfg(feature = "verbose")]
        println!("  All Elapse Obj. Num: {:?}", self.elapse_vec.len());

        // 小節先頭ならば、拍子の変更を確認
        self.limit_for_deb = 0;
        // change beat event
        if self.tg.change_meter_at_msrtop() {
            *crnt_ = self.tg.get_crnt_tick(); //再設定
            // composition は、小節の数え方を続けたまま、1 小節の拍数を新しい拍子に合わせる
            let (tick_for_onemsr, tick_for_beat) = self.tg.get_beat_tick();
            let beat_num = (tick_for_onemsr / tick_for_beat) as usize;
            for pt in self.piano_part.iter().chain(self.violin_part.iter()) {
                pt.borrow_mut().get_cmps_med().fit_meter(beat_num);
            }
        }
        // for GUI(8indicator)
        self.update_gui_at_msrtop();
    }
    fn play_elapse(&mut self, crnt_: &CrntTick) {
        // すべての Elapse Obj. のうち、現在の時点までのイベントを持つものを処理する
        let mut debcnt = 0;
        while let Some(sched) = self.queue.pick_up_first(crnt_) {
            let felps = Rc::clone(&sched.elps);
            #[cfg(feature = "verbose")]
            {
                let et = felps.borrow().id();
                let mt = self.msr_tick_of(felps.borrow().next().0);
                println!(
                    "<{:>02}:{:>04}> pid: {:?}, sid: {:?}, type: {:?}, nmsr: {:?}, ntick: {:?}",
                    crnt_.msr, crnt_.tick_in_msr, et.pid, et.sid, et.elps_type, mt.0, mt.1
                );
            }
            felps.borrow_mut().process(crnt_, self);
            // process() で次の時点が変わるので、入れ直す
            self.schedule(sched.seq, Rc::clone(&felps));
            debcnt += 1;
            if debcnt > 80 {
                // 80以上のイベントがあったら、何かがおかしい
                let mt = self.msr_tick_of(felps.borrow().next().0);
                println!(
                    "Too many events! cnt: {}, id: {:?}, nmsr: {:?}, ntick: {:?}",
                    debcnt,
                    felps.borrow().id(),
                    mt.0,
                    mt.1
                );
            }
            assert!(debcnt < 100, "Last ID:{:?}", felps.borrow().id()); // ERR_SE10
            if self.limit_for_deb < debcnt {
                self.limit_for_deb = debcnt;
            }
        }
    }
    //*******************************************************************
    //      handle message
    //*******************************************************************
    fn handle_msg(&mut self, msg: Result<ElpsMsg, TryRecvError>) -> bool {
        match msg {
            Ok(n) => {
                match n {
                    Ctrl(m) => {
                        if m == MsgCtrl::Quit {
                            return true;
                        } else {
                            self.parse_elps_msg(n)
                        }
                    }
                    _ => self.parse_elps_msg(n),
                }
                //if n[0] == MSG_QUIT {return true;}
                //else {self.parse_msg(n);}
            }
            Err(TryRecvError::Disconnected) => return true, // Wrong!
            Err(TryRecvError::Empty) => return false,       // No event
        }
        false
    }
    fn parse_elps_msg(&mut self, msg: ElpsMsg) {
        match msg {
            Ctrl(m) => self.ctrl_msg(m),
            Sync(m) => self.sync(m),
            Rit(m) => self.rit(m),
            Set(m) => self.setting_cmnd(m),
            Efct(m) => self.efct(m),
            SetMeter(m) => self.set_meter(m, None),
            SetMeterAt(msr, m) => self.set_meter(m, Some(msr)),
            SetElasticity(m) => self.tg.change_elastic_param(m[0], m[1]),
            Phr(m0, mv) => self.phrase(m0, mv),
            Cmp(m0, mv) => self.composition(m0, mv),
            PhrX(m) => self.del_phrase(m),
            CmpX(m) => self.del_composition(m),
            Direct(m) => self.direct(m),
            _ => (),
        }
    }
    fn ctrl_msg(&mut self, msg: MsgCtrl) {
        if msg == MsgCtrl::Start {
            self.start(false);
        } else if msg == MsgCtrl::Stop {
            self.stop();
        } else if msg == MsgCtrl::Fine
            || msg == MsgCtrl::FineNext2Bar
            || msg == MsgCtrl::FineNext2Beat
            || msg == MsgCtrl::FineNext3Beat
            || msg == MsgCtrl::FineNext4Beat
        {
            self.fine(msg);
        } else if msg == MsgCtrl::Panic {
            self.panic();
        } else if msg == MsgCtrl::Resume {
            self.start(true);
        } else if msg == MsgCtrl::Clear {
            self.clear_elapse();
        } else if msg == MsgCtrl::MidiReconnect {
            self.reconnect();
        }
    }
    fn midi_chord_out(&mut self, crnt_: &CrntTick) {
        // Flow Part の和音を MIDI OUT する
        let mut keynote = 0;
        if let Some(fl) = self.piano_part[FLOW_PART].borrow_mut().get_flow() {
            keynote = fl.borrow().get_keynote();
        }
        let (root, tbl) = {
            let mut pt_borrow = self.piano_part[FLOW_PART].borrow_mut();
            let cmp_med = pt_borrow.get_cmps_med();
            cmp_med.get_chord(crnt_)
        };
        self.midi_out_ext(0xa0, 0x7f, keynote);
        self.midi_out_ext(0xa0, root as u8, tbl as u8);
    }
    fn send_msg_to_ui(&self, msg: UiMsg) {
        if let Err(e) = self.ui_hndr.send(msg) {
            println!("Something happened on MPSC for UI! {}", e);
        }
    }
    fn send_msg_to_rx(&self, msg: ElpsMsg) {
        if let Err(e) = self.tx_ctrl.send(msg) {
            println!("Something happened on MPSC To MIDIRx! {}", e);
        }
    }
    /// MIDI を受信したら true を返す
    fn check_rcv_midi(&mut self, crnt_: &CrntTick) -> bool {
        match self.rx_hndr.try_recv() {
            Ok(rxmsg) => {
                if let MIDIRx(sts, nt, vel, extra) = rxmsg {
                    self.rcv_midi_msg(crnt_, sts, nt, vel, extra);
                }
                true
            }
            Err(TryRecvError::Disconnected) => false, // Wrong!
            Err(TryRecvError::Empty) => false,
        }
    }
    fn rcv_midi_msg(&mut self, crnt_: &CrntTick, sts: u8, nt: u8, vel: u8, ex: u8) {
        if sts & 0x0f == 0x0a {
            // 0a ch <from another loopian>
            if !self.during_play {
                // pattern 再生中は、External Loopian とは繋がない
                if sts & 0xe0 == 0x80 {
                    // LED を光らせる
                    self.mdx.midi_out_for_led(sts, nt, vel);
                } else if sts & 0xf0 == 0xa0 {
                    // Flow Part に和音を設定する
                    if let Some(fl) = self.piano_part[FLOW_PART].borrow_mut().get_flow() {
                        fl.borrow_mut().set_chord_for_noplay(nt, vel, ex);
                    }
                }
            }
        } else {
            // 0b/0c midi input ch <from ORBIT/QUBIT>
            if (sts & 0xe0) == 0x80 {
                // Note On/Off Message
                if let Some(flow) = self.get_flow() {
                    flow.borrow_mut().rcv_midi(self, crnt_, sts & 0xf0, nt, vel);
                }
            } else if (sts & 0xf0) == 0xc0 {
                // PCN は Pattern 切り替えに使用する
                self.send_msg_to_ui(UiMsg::ChangePtn(nt));
            }
        }
    }
    //*******************************************************************
    //      Direct Play
    //*******************************************************************
    const DIRECT_VELOCITY: u8 = 100;
    fn direct(&mut self, msg: MsgDirect) {
        match msg {
            MsgDirect::NoteOn(part, note) => self.direct_note_on(part, note),
            MsgDirect::NoteOff(part, note) => {
                if let Some(idx) = self
                    .direct_notes
                    .iter()
                    .position(|d| d.part == part && d.note == note)
                {
                    let dn = self.direct_notes.remove(idx);
                    self.direct_note_off(dn);
                }
            }
            MsgDirect::AllOff => {
                for dn in std::mem::take(&mut self.direct_notes) {
                    self.direct_note_off(dn);
                }
            }
        }
    }
    fn direct_note_on(&mut self, part: i16, note: u8) {
        let real_note = note as i32 + self.current_key as i32;
        if real_note < MIN_NOTE_NUMBER as i32 || real_note > MAX_NOTE_NUMBER as i32 {
            println!("DirectPlay: => Note Limit Failed!! Num:{}", real_note);
            return;
        }
        let real_note = real_note as u8;
        let midi_ch = match part as usize {
            VIOLIN1 => midi_ch(InstPart::Violin1),
            VIOLIN2 => midi_ch(InstPart::Violin2),
            _ => midi_ch(InstPart::Kbd),
        };
        self.inc_key_map(real_note, Self::DIRECT_VELOCITY, midi_ch);
        self.direct_midi_out(midi_ch, 0x90, real_note, Self::DIRECT_VELOCITY);
        self.direct_notes.push(DirectNote {
            part,
            note,
            real_note,
            midi_ch,
        });
    }
    fn direct_note_off(&mut self, dn: DirectNote) {
        if self.dec_key_map(dn.real_note, dn.midi_ch) == SameKeyState::Last {
            self.direct_midi_out(dn.midi_ch, 0x80, dn.real_note, 0x40);
        }
    }
    /// 出力先は Phrase の音（GenericNote::midi_out）と同じ
    fn direct_midi_out(&mut self, midi_ch: u8, status: u8, num: u8, vel: u8) {
        if midi_ch == 0 {
            self.midi_out(status, num, vel);
        } else {
            self.midi_out2(status | midi_ch, num, vel);
        }
    }
    //*******************************************************************
    //      Control Message
    //*******************************************************************
    fn start(&mut self, resume: bool) {
        // 再生中の resume は、fermata で止まっているときだけ受け付ける
        if self.during_play && !(resume && self.tg.is_fermata()) {
            if resume {
                println!(">>>Resume is ignored: not in fermata");
            }
            return;
        }

        // 開始ののりしろ: 全パートのフレーズの lead（のりしろ 480 + 弱起の長さ）の最大
        // （フレーズがなければ 480）。これだけ鳴らし始める小節の頭より前から時刻を進めるので、
        // play・resume から最初の音（弱起があれば弱起の頭）までは、いつも 480 tick になる
        let margin = self
            .piano_part
            .iter()
            .chain(self.violin_part.iter())
            .map(|x| x.borrow().start_lead())
            .max()
            .unwrap_or(LOOP_MARGIN);

        self.during_play = true;
        self.tg
            .start(self.crnt_time, self.bpm_stock, resume, margin);
        let at = self.tg.start_tick();
        for slot in self.elapse_vec.iter() {
            slot.elps.borrow_mut().start(at);
        }
        self.reschedule_all();
        self.send_msg_to_rx(ElpsMsg::Ctrl(MsgCtrl::Start));
        #[cfg(feature = "verbose")]
        println!("<Start Playing! in stack_elapse> M:{}", self.tg.start_msr());
    }
    fn panic(&mut self) {
        self.midi_out(0xb0, 0x78, 0x00);
    }
    fn stop(&mut self) {
        if !self.during_play {
            return;
        }
        self.during_play = false;
        // stop でも fine でも、予約されていた rit. と fine はクリアする
        self.tg.stop();
        self.fine_stock = None;
        self.last_crnt_tick = CrntTick::reset(self.last_crnt_tick.tick_for_onemsr);
        let stop_vec = self.elapse_list();
        for elps in stop_vec.iter() {
            elps.borrow_mut().stop(self);
        }
        // destroy flag の立った elapse obj.を回収
        self.destroy_finished_elps();
        self.queue.clear();
    }
    fn clear_elapse(&mut self) {
        let clear_vec = self.elapse_list();
        for elps in clear_vec.iter() {
            elps.borrow_mut().clear(self);
        }
    }
    fn reconnect(&mut self) {
        let (_c, e) = MidiTx::connect();
        if let Some(err) = e {
            println!("{}", err);
        } else {
            self.send_msg_to_rx(Ctrl(MsgCtrl::MidiReconnect));
        }
    }
    fn fine(&mut self, msg: MsgCtrl) {
        if msg == MsgCtrl::Fine {
            if self.tg().get_bpm() == 0 {
                self.stop();
            } else {
                self.fine_stock = Some(FineType::NextBar);
            }
        } else if msg == MsgCtrl::FineNext2Bar {
            self.fine_stock = Some(FineType::Next2Bar);
        } else if msg == MsgCtrl::FineNext2Beat {
            self.fine_stock = Some(FineType::NextBeat(1));
        } else if msg == MsgCtrl::FineNext3Beat {
            self.fine_stock = Some(FineType::NextBeat(2));
        } else if msg == MsgCtrl::FineNext4Beat {
            self.fine_stock = Some(FineType::NextBeat(3));
        }
    }
    fn call_sync(&mut self, min: usize, max: usize) {
        for i in min..=max {
            let part = self.piano_part[i].clone();
            let crnt_ = self.last_crnt_tick;
            part.borrow_mut().set_sync(&crnt_, self);
        }
    }
    fn call_pedal_sync(&mut self, min: usize, max: usize) {
        for i in min..=max {
            let part = self.pedal_part[i - DAMPER_PART].clone();
            part.borrow_mut().set_sync();
        }
    }
    fn call_violin_sync(&mut self, min: usize, max: usize) {
        for i in min..=max {
            let part = self.violin_part[i - VIOLIN1].clone();
            let crnt_ = self.last_crnt_tick;
            part.borrow_mut().set_sync(&crnt_, self);
        }
    }
    fn sync(&mut self, msg: MsgSync) {
        match msg {
            MsgSync::Part(part) if part < MAX_KBD_PART as i16 => {
                self.call_sync(part as usize, part as usize)
            }
            MsgSync::Part(part) if (VIOLIN1..=VIOLIN2).contains(&(part as usize)) => {
                self.call_violin_sync(part as usize, part as usize)
            }
            MsgSync::Left => self.call_sync(LEFT1, LEFT2),
            MsgSync::Right => self.call_sync(RIGHT1, RIGHT2),
            MsgSync::All => {
                self.call_sync(LEFT1, RIGHT2);
                self.call_violin_sync(VIOLIN1, VIOLIN2);
                self.call_pedal_sync(DAMPER_PART, SHIFT_PART);
            }
            _ => {}
        }
    }
    fn rit(&mut self, msg: MsgRit) {
        match msg {
            MsgRit::Strength {
                strength,
                bar,
                after,
                from,
                to,
            } => {
                if !self.during_play {
                    return;
                }
                let strength_val = match strength {
                    RitStrength::Poco => 80,
                    RitStrength::Nrm => 60,
                    RitStrength::Mlt => 40,
                };
                // fine に向かっている rit. のあとには続けない
                if self.fine_stock.is_some() && self.tg.is_rit_chained() {
                    println!(">>>Rit. is ignored: rit. to fine is running");
                    return;
                }
                let rit_end = match after {
                    RitAfter::Atmp | RitAfter::Fine => RitEnd::Atmp,
                    RitAfter::Fermata => RitEnd::Wait,
                    RitAfter::Bpm(bpm) => RitEnd::Bpm(bpm),
                    RitAfter::Hold { ms, bpm } => {
                        RitEnd::Hold(Duration::from_millis(ms as u64), bpm)
                    }
                };
                let end_msr = match from {
                    Some(at) => self.tg.reserve_rit(RitSpec {
                        ratio: strength_val,
                        start: self.tempo_pos(at),
                        bar: bar as i32,
                        to,
                        after: rit_end,
                    }),
                    None => self.tg.prepare_rit(strength_val, bar as i32, rit_end),
                };
                if after == RitAfter::Fine {
                    // rit. が終わる小節の頭で止まる
                    let remain = end_msr - self.tg.get_crnt_tick().msr;
                    self.fine_stock = Some(FineType::NextNBar(remain));
                } else if matches!(self.fine_stock, Some(FineType::NextNBar(_))) {
                    // 準備中の rit.fine を fine なしの rit. で置き換えたので、fine も取り消す
                    self.fine_stock = None;
                }
            }
            MsgRit::Riten(rate) => {
                let rate = rate.clamp(-90, 90);
                self.tg.set_relative_tempo(rate);
            }
            MsgRit::Fermata { at, ms } => {
                if self.during_play {
                    let hold = ms.map(|ms| Duration::from_millis(ms as u64));
                    self.tg.reserve_fermata(self.tempo_pos(at), hold);
                }
            }
        }
    }
    fn tempo_pos(&self, at: MsrPos) -> TempoPos {
        TempoPos::MsrBeat(at.msr.unwrap_or(self.tg.next_msr()), at.pos)
    }
    fn set_bpm(&mut self, at: MsrPos, bpm: i16) {
        self.bpm_stock = bpm;
        if self.during_play {
            self.tg.reserve_bpm(self.tempo_pos(at), bpm);
        }
    }
    fn setting_cmnd(&mut self, msg: MsgSet) {
        match msg {
            MsgSet::Bpm(bpm) => {
                let next_msr_top = MsrPos {
                    msr: None,
                    pos: BeatPos::TOP,
                };
                self.set_bpm(next_msr_top, bpm);
            }
            MsgSet::BpmAt(at, bpm) => self.set_bpm(at, bpm),
            MsgSet::Key(key) => {
                self.current_key = key as u8;
                self.piano_part
                    .iter()
                    .for_each(|x| x.borrow_mut().change_key(key as u8));
            }
            MsgSet::Turn(turn) => {
                self.piano_part
                    .iter_mut()
                    .for_each(|x| x.borrow_mut().set_turnnote(turn));
            }
            MsgSet::CurrentMsr(msr) => {
                if self.during_play {
                    self.stop();
                }
                self.tg.set_crnt_msr(msr as i32);
            }
            MsgSet::FlowTickResolution(resolution) => {
                if let Some(fl) = self.piano_part[FLOW_PART].borrow_mut().get_flow() {
                    fl.borrow_mut().set_tick_resolution(resolution as i32);
                }
            }
            MsgSet::FlowVelocity(velocity) => {
                println!("Set Flow Velocity: {}", velocity);
                if let Some(fl) = self.piano_part[FLOW_PART].borrow_mut().get_flow() {
                    fl.borrow_mut().set_velocity(velocity);
                }
            }
            MsgSet::FlowStaticScale(scale) => {
                println!("Set Flow Static Scale: {}", scale);
                if let Some(fl) = self.piano_part[FLOW_PART].borrow_mut().get_flow() {
                    fl.borrow_mut().set_static_scale(scale);
                }
            }
            MsgSet::MidiInputCh(ch) => {
                println!("Set Flow MIDI Input Ch(Elapse): {}", ch);
                self.send_msg_to_rx(ElpsMsg::Set(MsgSet::MidiInputCh(ch)));
            }
        }
    }
    fn efct(&mut self, msg: MsgEfct) {
        match msg {
            MsgEfct::Dmp(dmp) => {
                self.pedal_part[0].borrow_mut().set_position(dmp);
            }
            MsgEfct::Cc70(cc70) => {
                let val = if cc70 > 127 { 127 } else { cc70 as u8 };
                self.midi_out(0xb0, 70, val);
            }
        }
    }
    /// 拍子だけを変える。鳴っているループ（フレーズ、composition、ペダル）は止めず、頭にも戻さない。
    /// 揃え直したいときは、ユーザーが改めて sync を送る
    /// at_msr: 次の小節より後の小節から変えるとき、その小節
    fn set_meter(&mut self, msg: [i16; 2], at_msr: Option<i32>) {
        let meter = Meter(msg[0] as i32, msg[1] as i32);
        if self.during_play {
            // 次の小節頭から。鳴り終わったあとの小節頭を、新しい小節線で数え直す
            self.tg.reserve_meter(meter, at_msr);
            let crnt_ = self.last_crnt_tick;
            let parts: Vec<_> = self
                .piano_part
                .iter()
                .chain(self.violin_part.iter())
                .cloned()
                .collect();
            for pt in parts {
                pt.borrow_mut().meter_reserved(&crnt_, self);
            }
        } else {
            self.tg.set_meter(meter);
            self.last_crnt_tick.tick_for_onemsr = self.tg.get_beat_tick().0;
        }
    }
    fn phrase(&mut self, part_num: i16, evts: PhrData) {
        println!("Received Phrase Message! Part: {}", part_num);
        let crnt_ = self.last_crnt_tick;
        if (0..MAX_KBD_PART).contains(&(part_num as usize)) {
            let pt = self.piano_part[part_num as usize].clone();
            pt.borrow_mut().rcv_phr_msg(evts, &crnt_, self);
        } else if (DAMPER_PART..=SHIFT_PART).contains(&(part_num as usize)) {
            let pt = self.pedal_part[part_num as usize - DAMPER_PART].clone();
            pt.borrow_mut().rcv_phr_msg(evts, &crnt_, self);
        } else if (VIOLIN1..=VIOLIN2).contains(&(part_num as usize)) {
            let pt = self.violin_part[part_num as usize - VIOLIN1].clone();
            pt.borrow_mut().rcv_phr_msg(evts, &crnt_, self);
        }
    }
    fn composition(&mut self, part_num: i16, evts: CmpData) {
        println!("Received Composition Message! Part: {}", part_num);
        let crnt_ = self.last_crnt_tick;
        // cmd は、拍子変更の予約も反映した拍子で composition を読んでいるので、予約を含めた最後の拍子で読む
        let beat_tick = self.tg.meter_map().latest_beat_tick();
        if (0..MAX_ALL_KBD_PART).contains(&(part_num as usize)) {
            let pt = self.piano_part[part_num as usize].clone();
            pt.borrow_mut().rcv_cmps_msg(evts, beat_tick, &crnt_, self);
        } else if (VIOLIN1..=FLOW_VN_PART).contains(&(part_num as usize)) {
            let pt = self.violin_part[part_num as usize - VIOLIN1].clone();
            pt.borrow_mut().rcv_cmps_msg(evts, beat_tick, &crnt_, self);
        }
    }
    #[allow(dead_code)]
    fn del_phrase(&mut self, part_num: i16) {
        println!("Deleted Phrase Message! Part: {}", part_num);
        if (0..MAX_KBD_PART).contains(&(part_num as usize)) {
            self.piano_part[part_num as usize].borrow_mut().del_phr();
        } else if (VIOLIN1..=VIOLIN2).contains(&(part_num as usize)) {
            self.violin_part[part_num as usize - VIOLIN1]
                .borrow_mut()
                .del_phr();
        }
    }
    fn del_composition(&mut self, part_num: i16) {
        println!("Deleted Composition Message! Part: {}", part_num);
        self.composition(part_num, CmpData::empty());
    }
    //*******************************************************************
    //      Pick out playable
    //*******************************************************************
    /// Elapse を、今の next() でキューに入れる
    fn schedule(&mut self, seq: u64, elps: Rc<RefCell<dyn Elapse>>) {
        self.queue.schedule(seq, elps);
    }
    /// すべての Elapse を、今の next() でキューに入れ直す
    fn reschedule_all(&mut self) {
        self.queue
            .reschedule_all(self.elapse_vec.iter().map(|s| (s.seq, Rc::clone(&s.elps))));
    }
    fn elapse_list(&self) -> Vec<Rc<RefCell<dyn Elapse>>> {
        self.elapse_vec.iter().map(|s| Rc::clone(&s.elps)).collect()
    }
    /// デバッグ表示用の (小節, 小節内 tick)
    fn msr_tick_of(&self, next: NextTick) -> (i32, i32) {
        match next {
            NextTick::At(t) => self.tg.meter_map().to_msr_tick(t),
            NextTick::Finished => (FULL, 0),
        }
    }
    fn destroy_finished_elps(&mut self) {
        // 残りの順番は変えずに、終わったものだけを一度の走査で取り除く
        self.elapse_vec
            .retain(|slot| !slot.elps.borrow().destroy_me());
    }
    //*******************************************************************
    //      Update GUI
    //*******************************************************************
    fn update_gui_at_msrtop(&mut self) {
        if self.during_play {
            self.send_msg_to_ui(UiMsg::NewMeasure);
        }
    }
    /// 50-60msec に一度、表示更新のイベントを Main Thread に送る
    fn update_gui(&mut self) {
        let diff = self.crnt_time - self.display_time;
        if diff > Duration::from_millis(50 + self.flac) {
            // 表示が周期的にならないように、間隔をバラす
            self.display_time = self.crnt_time;
            // beat
            let beat = self.tg.get_meter();
            self.send_msg_to_ui(UiMsg::Meter(beat.0, beat.1));
            // bpm
            self.send_msg_to_ui(UiMsg::BpmUi(self.get_bpm(), self.tg.get_bpm_rate()));
            // tick（開始ののりしろの間は、鳴らし始める小節の 1 拍目のまま）
            // そこで止めたときも同じ。resume も、この小節から始まる
            let (m, b, t, _c) = if self.tg.get_tick().0 < self.tg.start_msr() {
                (self.tg.start_msr(), 1, 0, 0)
            } else {
                self.tg.get_tick()
            };
            self.send_msg_to_ui(UiMsg::TickUi(self.during_play, m, b, t));
            // part
            let crnt_ = self.tg.get_crnt_tick();
            for i in 0..(MAX_KBD_PART + MAX_VIOLIN_PART) {
                let part_ui = if i < MAX_KBD_PART {
                    self.piano_part[i].borrow_mut().gen_part_indicator(&crnt_)
                } else {
                    self.violin_part[i - MAX_KBD_PART]
                        .borrow_mut()
                        .gen_part_indicator(&crnt_)
                };
                let exist = part_ui.exist;
                if exist {
                    self.send_msg_to_ui(UiMsg::PartUi(i, part_ui));
                } else if self.part_ui_old[i] {
                    // 前回はあったのに今回はない場合、消すイベントを送る
                    self.send_msg_to_ui(UiMsg::PartUi(i, PartUi::default()));
                }
                self.part_ui_old[i] = exist;
            }
            self.flac = (t % 10) as u64;
        }
    }
    pub fn get_bpm(&self) -> i16 {
        if self.during_play {
            self.tg.get_real_bpm()
        } else {
            self.bpm_stock
        }
    }
}
