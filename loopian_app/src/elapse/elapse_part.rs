//  Created by Hasebe Masahiko on 2023/01/31
//  Copyright (c) 2023 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use std::cell::RefCell;
use std::rc::Rc;

use super::elapse_base::*;
use super::elapse_flow::Flow;
use super::meter_map::AbsTick;
use super::stack_elapse::ElapseStack;
use super::tickgen::CrntTick;
use crate::common::lpnlib::*;
use crate::elapse_loop::cmps_map::*;
use crate::elapse_loop::elapse_loop_phr::*;
use crate::elapse_loop::phr_loop_mng::PhrLoopManager;

#[derive(Debug, Copy, Clone)]
pub struct PartBasicPrm {
    pub part_num: u32,
    pub keynote: u8,
    pub sync_flag: bool,
}

//*******************************************************************
//          Part Struct
//*******************************************************************
pub struct Part {
    id: ElapseId,
    priority: ElapsePriority,

    inst_part: InstPart,
    during_play: bool,
    keynote: u8,
    next_msr_top: AbsTick, // 次の小節頭
    pm: PhrLoopManager,
    cm: CmpsLoopMediator,
    flow: Option<Rc<RefCell<Flow>>>,
    sync_next_msr_flag: bool,
    start_flag: bool,
}
//*******************************************************************
impl Part {
    pub fn new(
        num: u32,
        flow: Option<Rc<RefCell<Flow>>>,
        inst_part: InstPart,
    ) -> Rc<RefCell<Part>> {
        let new_id = ElapseId {
            pid: 0,
            sid: num,
            elps_type: ElapseType::TpPart,
        };
        Rc::new(RefCell::new(Self {
            id: new_id,
            priority: PRI_PART,
            inst_part,
            during_play: false,
            keynote: 0,
            next_msr_top: AbsTick::new(0),
            pm: PhrLoopManager::new(inst_part),
            cm: CmpsLoopMediator::new(),
            flow,
            sync_next_msr_flag: false,
            start_flag: false,
        }))
    }
    pub fn change_key(&mut self, knt: u8) {
        self.keynote = knt; // 0-11
        if let Some(fl) = &self.flow {
            fl.borrow_mut().set_keynote(knt);
        }
        self.pm.set_keynote_stock(knt);
    }
    pub fn rcv_phr_msg(&mut self, msg: PhrData, crnt_: &CrntTick, estk_: &mut ElapseStack) {
        let pbp = PartBasicPrm {
            part_num: self.id.sid,
            keynote: self.keynote,
            sync_flag: self.sync_next_msr_flag,
        };
        let is_vari = matches!(msg.vari, PhraseAs::Variation(_));
        self.pm.rcv_phrase(msg, crnt_, estk_, pbp, self.during_play);
        if is_vari {
            self.review_variation(crnt_, estk_);
        }
    }
    pub fn del_phr(&mut self) {
        self.pm.del_phrase();
    }
    pub fn rcv_cmps_msg(
        &mut self,
        msg: CmpData,
        (msr, tick): (i32, i32),
        crnt_: &CrntTick,
        estk_: &ElapseStack,
    ) {
        self.cm.rcv_cmp(msg, msr, tick);
        self.review_variation(crnt_, estk_);
    }
    /// 次の小節から始まる composition（小節の予定）を受け取ったときは、
    /// 小節頭で決めた次の小節の Variation を決め直す
    fn review_variation(&mut self, crnt_: &CrntTick, estk_: &ElapseStack) {
        if !self.during_play || self.start_flag {
            return;
        }
        let mm = estk_.tg().meter_map();
        let body_next = mm.next_msr_top(crnt_.tick);
        let mut future = *crnt_;
        future.msr = mm.to_msr_tick(body_next).0;
        future.tick_in_msr = 0;
        if self.cm.starts_at(future.msr) {
            let vari_num = self.check_variation(&future);
            self.pm.reserve_variation(vari_num, body_next);
        }
    }
    /// CmpsLoopMediator を取得する
    pub fn get_cmps_med(&mut self) -> &mut CmpsLoopMediator {
        &mut self.cm
    }
    pub fn get_phr(&self) -> Option<&Rc<RefCell<PhraseLoop>>> {
        self.pm.get_phr()
    }
    pub fn get_flow(&self) -> Option<Rc<RefCell<Flow>>> {
        self.flow.clone()
    }
    pub fn set_turnnote(&mut self, tn: i16) {
        self.pm.set_turnnote(tn);
    }
    /// 拍子変更を予約したあとにコールされる（鳴っているループは止めない）
    pub fn meter_reserved(&mut self, crnt_: &CrntTick, estk_: &mut ElapseStack) {
        let pbp = PartBasicPrm {
            part_num: self.id.sid,
            keynote: self.keynote,
            sync_flag: self.sync_next_msr_flag,
        };
        self.pm.meter_reserved(crnt_, estk_, pbp);
    }
    /// sync command 発行時にコールされる
    pub fn set_sync(&mut self, crnt_: &CrntTick, estk_: &mut ElapseStack) {
        self.cm.state_reserve = true;
        self.sync_next_msr_flag = true; // sync command 発行時は true
        self.pm.sync(
            crnt_,
            estk_,
            PartBasicPrm {
                part_num: self.id.sid,
                keynote: self.keynote,
                sync_flag: true, // sync command 発行時は true
            },
        );
    }
    pub fn gen_part_indicator(&mut self, crnt_: &CrntTick) -> PartUi {
        let mut exist = true;
        let mut flow = false;
        let mut chord_name = "".to_string();
        let mut msr_in_loop = 0;
        let mut all_msrs = 0;
        if !self.during_play {
            exist = false;
        } else if self.pm.whole_tick() != 0 {
            if let Some(a) = self.pm.gen_msrcnt(crnt_) {
                (msr_in_loop, all_msrs) = a;
            } else {
                exist = false;
            }
            chord_name = self.get_cmps_med().get_chord_name(crnt_);
        } else if self.flow.is_some() {
            chord_name = self.get_cmps_med().get_chord_name(crnt_).to_string();
            flow = true;
        } else {
            exist = false;
        }
        PartUi {
            exist,
            msr_in_loop,
            all_msrs,
            flow,
            chord_name,
        }
    }
    /// 再生を始めるときに、鳴らし始める小節の頭より前に要る tick 数（フレーズがなければ LOOP_MARGIN）
    /// このパートのフレーズの lead（のりしろ + 弱起の長さ。`PhrStock` を参照）の最大
    pub fn start_lead(&self) -> i32 {
        self.pm.start_lead()
    }
    /// Composition の Variation 番号（0: なし）
    fn check_variation(&mut self, crnt_: &CrntTick) -> usize {
        self.get_cmps_med().get_vari_num(crnt_) as usize
    }
}
//*******************************************************************
impl Elapse for Part {
    /// id を得る
    fn id(&self) -> ElapseId {
        self.id
    }
    /// priority を得る
    fn prio(&self) -> ElapsePriority {
        self.priority
    }
    /// 次に呼ばれる時点を返す（次の小節頭と、Phrase Loop の次の判断の時点の早いほう）
    fn next(&self) -> (NextTick, bool) {
        let mut next = self.next_msr_top;
        if self.during_play
            && let Some(dcs) = self.pm.next_decision()
        {
            next = next.min(dcs);
        }
        (NextTick::At(next), false)
    }
    /// User による start/play 時にコールされる at: 鳴らし始める小節の頭 − 開始ののりしろ
    fn start(&mut self, at: AbsTick) {
        self.during_play = true;
        self.start_flag = true;
        self.next_msr_top = at;
        self.pm.start();
    }
    /// User による stop 時にコールされる
    fn stop(&mut self, _estk: &mut ElapseStack) {
        self.during_play = false;
        self.pm.stop();
    }
    /// 再生データを消去
    fn clear(&mut self, _estk: &mut ElapseStack) {
        self.pm = PhrLoopManager::new(self.inst_part);
        self.cm = CmpsLoopMediator::new();
    }
    /// 小節頭と、Phrase Loop の判断の時点でコールされる
    fn process(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack) {
        let pbp = PartBasicPrm {
            part_num: self.id.sid,
            keynote: self.keynote,
            sync_flag: self.sync_next_msr_flag,
        };
        if self.start_flag || crnt_.tick >= self.next_msr_top {
            // 小節先頭。start 直後は、鳴らし始める小節の前（開始ののりしろの間）
            let body_next = estk.tg().meter_map().next_msr_top(crnt_.tick);
            let next_msr = estk.tg().meter_map().to_msr_tick(body_next).0;
            if self.start_flag {
                self.cm.start(next_msr);
            }
            self.cm.msrtop(crnt_, estk, pbp);
            let mut future = *crnt_;
            future.msr = next_msr; // 次の小節の頭（start 直後は、鳴らし始める小節）
            let vari_num = self.check_variation(&future);
            self.pm.msrtop(crnt_, estk, pbp, vari_num, body_next);
            if !self.start_flag {
                self.sync_next_msr_flag = false;
            }
            self.start_flag = false;
            // 次の小節の頭をセット
            self.next_msr_top = body_next;
        }
        // 次のループの判断など、時点に達したものを処理する
        self.pm.decide(crnt_, estk, pbp);
    }
    fn rcv_sp(&mut self, _msg: ElapseMsg, _msg_data: u8) {}
    /// 静的に存在するので、destroy はしない
    fn destroy_me(&self) -> bool {
        false
    }
}
