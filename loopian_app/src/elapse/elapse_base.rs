//  Created by Hasebe Masahiko on 2023/01/31
//  Copyright (c) 2023 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use super::meter_map::AbsTick;
use super::stack_elapse::ElapseStack;
use super::tickgen::CrntTick;

/// Timing Priority(pri) 数値が小さいほど優先度が高い（同じtickなら先に再生される）
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct ElapsePriority(u32);

pub const _PRI_NONE: ElapsePriority = ElapsePriority(1000);
pub const PRI_PART: ElapsePriority = ElapsePriority(100);
pub const PRI_FLOW: ElapsePriority = ElapsePriority(200);
pub const PRI_PHR_LOOP: ElapsePriority = ElapsePriority(300);
pub const PRI_DYNPTN: ElapsePriority = ElapsePriority(350);
pub const PRI_NOTE: ElapsePriority = ElapsePriority(400);
pub const PRI_DMPR: ElapsePriority = ElapsePriority(500);

#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub enum ElapseType {
    _TpNone,
    TpPart,
    TpPedalPart,
    TpPhraseLoop,
    TpClusterPattern,
    TpBrokenPattern,
    TpNote,
    TpFlow,
}

#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub enum ElapseMsg {
    _MsgNone,
}

/// 次に呼ばれる時点。derive(Ord) は書いた順に並ぶので、At(t) はどれも Finished より前になる
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum NextTick {
    At(AbsTick),
    Finished, // 役目を終えた。もう呼ばない
}

//*******************************************************************
//          Elapse Struct
//*******************************************************************
#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub struct ElapseId {
    pub pid: u32, // parent
    pub sid: u32, // self
    pub elps_type: ElapseType,
}

pub trait Elapse {
    /// id を得る
    #[allow(dead_code)]
    fn id(&self) -> ElapseId;
    /// priority を得る
    fn prio(&self) -> ElapsePriority;
    /// 次に呼ばれる時点を返す(bool:trueは、Floating Tickを意味する)
    fn next(&self) -> (NextTick, bool);
    /// User による start/play 時にコールされる at:開始ののりしろの分だけ前の位置
    fn start(&mut self, at: AbsTick);
    /// User による stop 時にコールされる
    fn stop(&mut self, estk: &mut ElapseStack);
    /// 再生データを消去
    fn clear(&mut self, estk: &mut ElapseStack);
    /// 再生 msr/tick に達したらコールされる
    fn process(&mut self, crnt_: &CrntTick, estk: &mut ElapseStack);
    /// 特定 elapse に message を送る
    #[allow(dead_code)]
    fn rcv_sp(&mut self, msg: ElapseMsg, msg_data: u8);
    /// 音価を変える（タイ）。鳴っている音は、鳴り始めから数え直す
    fn change_dur(&mut self, _dur: i32) {}
    /// 自クラスが役割を終えた時に True を返す
    fn destroy_me(&self) -> bool;
}
