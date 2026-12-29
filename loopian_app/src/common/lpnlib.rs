//  Created by Hasebe Masahiko on 2023/01/30.
//  Copyright (c) 2023 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//

#[derive(Copy, Clone, PartialEq)]
pub struct Meter(pub i32, pub i32); // 分子(numerator)/分母(denominator)

pub const DEFAULT_TICK_FOR_QUARTER: i32 = 480;
pub const DEFAULT_TICK_FOR_ONE_MEASURE: i32 = 1920; // 480 * 4
pub const TICK_4_4: f32 = (DEFAULT_TICK_FOR_QUARTER * 4) as f32;
pub const TICK_3_4: f32 = (DEFAULT_TICK_FOR_QUARTER * 3) as f32;

pub const END_OF_DATA: i32 = -1;
pub const NO_DATA: i32 = -1;
pub const FULL: i32 = 10000;
pub const _ALL_PART: i16 = -1;
pub const _KEEP: i32 = 0;
pub const LAST: i32 = 10000;
pub const MAX_MEASURE: i32 = 99999; // この小節が終わったら再生を止める（絶対 tick が i32 に収まる範囲）

pub const NO_ROOT: i16 = 0; // root = 1:Ib,2:I,3:I# ...
pub const NO_TABLE: i16 = 10000;
pub const NO_PED_TBL_NUM: i16 = 0; // 'X'
pub const _CANCEL: i16 = -1;
pub const NOTHING: i16 = -1;
pub const ENOUGH: i16 = -2;

// Amplitude Transition Modifiers (stored in AnaExpEvt.tick)
pub const AMP_CHANGE_IMMEDIATE: i16 = 0; // dyn(f) - immediate change
pub const AMP_REACH_NEXT_BAR: i16 = -1; // dyn(/f) - reach at next bar head
pub const AMP_CRESCENDO_COND: i16 = -2; // dyn(<f) - conditional crescendo
pub const AMP_DIMINUENDO_COND: i16 = -3; // dyn(>p) - conditional diminuendo

pub const MAX_PATTERN_NUM: u8 = 16; // Max Pattern Number

//*******************************************************************
//          小節と小節内 tick
//*******************************************************************
/// メインスレッド側（UI 表示、ファイルの自動ロード）で使う、小節単位の位置。
/// 演奏スレッドの「現在」は elapse::tickgen::CrntTick を使う
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct MsrTick {
    pub msr: i32,
    pub tick: i32, // 小節内 tick
    pub tick_for_onemsr: i32,
}
impl Default for MsrTick {
    fn default() -> Self {
        Self {
            msr: 0,
            tick: 0,
            tick_for_onemsr: DEFAULT_TICK_FOR_ONE_MEASURE,
        }
    }
}

//*******************************************************************
//          part count
//*******************************************************************
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum InstPart {
    Kbd,     // MIDI Ch 1
    Pedal,   // MIDI Ch 1
    Violin1, // MIDI Ch 2
    Violin2, // MIDI Ch 3
    Flow,
}
pub fn midi_ch(inst_part: InstPart) -> u8 {
    match inst_part {
        InstPart::Kbd => 0,
        InstPart::Violin1 => 1,
        InstPart::Violin2 => 2,
        InstPart::Pedal => 0,
        _ => 0,
    }
}
pub enum PtName {
    Left1 = 0,
    Left2 = 1,
    Right1 = 2,
    Right2 = 3,
    Flow = 4,
    Damper = 5,
    Sostenuto = 6,
    Shift = 7,
    Violin1 = 8,
    Violin2 = 9,
    FlowVn = 10,
}
// Comp 2(L)+2(R), Phrase 2(L)+2(R), Flow 1, Pedal 3(Damper,Sostenuto,Shift)
pub const LEFT1: usize = PtName::Left1 as usize;
pub const LEFT2: usize = PtName::Left2 as usize;
pub const RIGHT1: usize = PtName::Right1 as usize;
pub const RIGHT2: usize = PtName::Right2 as usize;
pub const MAX_LEFT_PART: usize = LEFT2 + 1;
pub const MAX_RIGHT_PART: usize = RIGHT2 - LEFT2;
pub const MAX_KBD_PART: usize = MAX_LEFT_PART + MAX_RIGHT_PART;
pub const MAX_VARIATION: usize = 10; // normal + vari(1-9)
pub const FLOW_PART: usize = PtName::Flow as usize; // Flow part
pub const MAX_ALL_KBD_PART: usize = PtName::Flow as usize + 1; // Flow part included
pub const DAMPER_PART: usize = PtName::Damper as usize; // Elapse inside Part
pub const SOSTENUTO_PART: usize = PtName::Sostenuto as usize; // Elapse inside Part
pub const SHIFT_PART: usize = PtName::Shift as usize; // Elapse inside Part
pub const MAX_PEDAL_PART: usize = PtName::Shift as usize + 1 - PtName::Damper as usize; // Damper, Sostenuto, Shift
pub const VIOLIN1: usize = PtName::Violin1 as usize; // Violin1 part
pub const VIOLIN2: usize = PtName::Violin2 as usize; // Violin2 part
pub const FLOW_VN_PART: usize = PtName::FlowVn as usize; // Flow Violin part
pub const MAX_VIOLIN_PART: usize = PtName::Violin2 as usize + 1 - PtName::Violin1 as usize; // Violin1, Violin2
pub const MAX_INST_PART: usize = MAX_KBD_PART + MAX_VIOLIN_PART;
pub const NONE_NUM: usize = 255;
pub const MAX_MIDI_CHANNELS: usize = 3;

//*******************************************************************
//          default value
//*******************************************************************
pub const DEFAULT_BPM: i16 = 100;
pub const DEFAULT_NOTE_NUMBER: u8 = 60; // C4
pub const MAX_NOTE_NUMBER: u8 = 108; // C8
pub const MIN_NOTE_NUMBER: u8 = 21; // A0
pub const INVALID: u8 = 255;
pub const RPT_HEAD: u8 = 253; // Head of Repeat
pub const NO_MIDI_VALUE: u8 = 128;
pub const DEFAULT_TURNNOTE: i16 = 5;
pub const DEFAULT_ARTIC: i16 = 100;

//*******************************************************************
//          Parameter Type
//*******************************************************************
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub enum NoteNum {
    #[default]
    NoNote,
    Num(u8), // 0-127
    Ofs(i16),
    Rest,
}
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub enum TrnsType {
    #[default]
    Com, // TRNS_COM: Common 変換
    Para,     // TRNS_PARA: Parallel 変換
    Arp(i16), // ARP: Arpeggio 変換, -n .. +n  : Note 差分
    NoTrns,   // 変換しない
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpType {
    // TYPE_EXP のときの atype
    #[default]
    Noped, // TYPE_BEAT の Note情報より先に置く
    ParaRoot, // note に並行移動の基本rootの値を書く(0-11)
    Artic,    // value に Staccato/legato の長さを書く(1-200%)
    Amp,      // value に Auto Amp の値を書く(-16..0..+16)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FineType {
    NextBar,       // 次の小節の頭で終了
    NextBeat(i32), // 次の小節の頭から(N+1)拍目で終了
    Next2Bar,      // 次の次の小節の頭で終了
    NextNBar(i32), // N回目の小節の頭で終了 (rit.fine.bar(N) 用)
    WaitForBeat(i32),
    WaitFor2Bar,
}

//*******************************************************************
//          UI->ELPS Message
//              []: meaning, < >: index, (a/b/c): selection
//*******************************************************************
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Amp {
    pub note_amp: i16, // note amplitude -16..0..+16
    // -16: %%%%, -12: %%%, -8: %%, -4: %, 0: --, +4: ^, +8: ^^, +12: ^^^, +16: ^^^^
    pub auto_amp: i16, // auto amplitude -16..0..+16
}
impl Amp {
    pub fn default() -> Self {
        Self {
            note_amp: 0,
            auto_amp: 0,
        }
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteLen {
    pub dur: i16,   // duration
    pub artic: i16, // 0..100..200[%] staccato/legato
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct NoteListEvt {
    pub tick: i16,           // tick
    pub notes: Vec<NoteNum>, // note number
    pub lens: Vec<NoteLen>,  // 音ごとの長さ（notes と同じ並び。タイで一部の音だけ伸びることがある）
    pub floating: bool,      // true: floating tick, false: not floating
    pub amp: Amp,            // amplitude
    pub trns: TrnsType,      // translation
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct NoteEvt {
    pub tick: i16,      // tick
    pub dur: i16,       // duration
    pub note: NoteNum,  // note number
    pub floating: bool, // true: floating tick, false: not floating
    pub amp: Amp,       // amplitude
    pub trns: TrnsType, // translation
    pub artic: i16,     // 0..100..200[%] staccato/legato
}
impl NoteEvt {
    pub fn from_note_list(list: &NoteListEvt, note: u8, len: NoteLen) -> Self {
        Self {
            tick: list.tick,
            dur: len.dur,
            note: NoteNum::Num(note),
            floating: list.floating,
            amp: list.amp,
            trns: list.trns,
            artic: len.artic,
        }
    }
}
//-------------------------------------------------------------------
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct BrkPatternEvt {
    pub tick: i16,      // tick
    pub dur: i16,       // duration
    pub lowest: i16,    // lowest note number -7..0..7 + base_note
    pub amp: Amp,       // amplitude
    pub max_count: i16, // max note count: 2-5
    pub figure: i16,    // figure of arpeggio: u/d/ux/dx(0-3,省略時は4)
    pub each_dur: i16,  // each note's duration
    pub artic: i16,     // 0..100..200[%] staccato/legato
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct ClsPatternEvt {
    pub tick: i16,      // tick
    pub dur: i16,       // duration
    pub lowest: i16,    // lowest note number -7..0..7 + base_note
    pub amp: Amp,       // amplitude
    pub max_count: i16, // max note count: 2-5
    pub arpeggio: i16,  // figure of arpeggio: 0,1-3
    pub each_dur: i16,  // each note's duration
    pub artic: i16,     // 0..100..200[%] staccato/legato
}
//-------------------------------------------------------------------
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct InfoEvt {
    pub tick: i16, // tick
    pub dur: i16,  // duration
    pub info: i16, // RPT_HEAD
}
impl InfoEvt {
    pub fn gen_repeat(tick: i16) -> Self {
        Self {
            tick,
            dur: 0,
            info: RPT_HEAD as i16, // default is repeat head
        }
    }
}
//-------------------------------------------------------------------
#[derive(Default, Clone, Debug, PartialEq, Eq, Copy)]
pub enum PedalPos {
    #[default]
    NoEvt, // no event
    Off,
    Half,
    Full,
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub enum PedalType {
    #[default]
    Damper,
    Sostenuto,
    Shift,
}
/// PedalEvt の beat で、小節の最後の拍を表す（小節の終わりで離す）。鳴らすときの拍子で、最後の拍に置く
pub const PEDAL_MSR_END: i16 = -1;
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct PedalEvt {
    pub msr: i16,           // measure number
    pub beat: i16,          // PEDAL_MSR_END: 小節の最後の拍
    pub front: bool,        // true: front of beat, false: back of beat
    pub position: PedalPos, // pedal position
}

//-------------------------------------------------------------------
//      Phrase Event
//-------------------------------------------------------------------
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhrEvt {
    Note(NoteEvt),
    NoteList(NoteListEvt),
    BrkPtn(BrkPatternEvt),
    ClsPtn(ClsPatternEvt),
    Damper(PedalEvt),
    Sostenuto(PedalEvt),
    Shift(PedalEvt),
    Info(InfoEvt),
}
impl PhrEvt {
    pub fn dur(&self) -> i16 {
        match self {
            PhrEvt::Note(e) => e.dur,
            PhrEvt::NoteList(e) => e.lens.iter().map(|l| l.dur).max().unwrap_or(0),
            PhrEvt::BrkPtn(e) => e.dur,
            PhrEvt::ClsPtn(e) => e.dur,
            PhrEvt::Info(e) => e.dur,
            _ => 0,
        }
    }
    pub fn set_dur(&mut self, dur: i16) {
        match self {
            PhrEvt::Note(e) => e.dur = dur,
            PhrEvt::NoteList(e) => e.lens.iter_mut().for_each(|l| l.dur = dur),
            PhrEvt::BrkPtn(e) => e.dur = dur,
            PhrEvt::ClsPtn(e) => e.dur = dur,
            PhrEvt::Info(e) => e.dur = dur,
            _ => {}
        }
    }
    pub fn tick(&self) -> i16 {
        match self {
            PhrEvt::Note(e) => e.tick,
            PhrEvt::NoteList(e) => e.tick,
            PhrEvt::BrkPtn(e) => e.tick,
            PhrEvt::ClsPtn(e) => e.tick,
            PhrEvt::Info(e) => e.tick,
            _ => 0,
        }
    }
    pub fn set_tick(&mut self, tick: i16) {
        match self {
            PhrEvt::Note(e) => e.tick = tick,
            PhrEvt::NoteList(e) => e.tick = tick,
            PhrEvt::BrkPtn(e) => e.tick = tick,
            PhrEvt::ClsPtn(e) => e.tick = tick,
            PhrEvt::Info(e) => e.tick = tick,
            _ => {}
        }
    }
    pub fn set_artic(&mut self, artic: i16) {
        match self {
            PhrEvt::Note(e) => e.artic = artic,
            PhrEvt::NoteList(e) => e.lens.iter_mut().for_each(|l| l.artic = artic),
            PhrEvt::BrkPtn(e) => e.artic = artic,
            PhrEvt::ClsPtn(e) => e.artic = artic,
            _ => {}
        }
    }
    pub fn note(&self) -> NoteNum {
        match self {
            PhrEvt::Note(e) => e.note,
            PhrEvt::NoteList(e) => e.notes[e.notes.len() - 1], // last note
            //    PhrEvt::BrkPtn(e) => e.note,
            //    PhrEvt::ClsPtn(e) => e.note,
            //    PhrEvt::Info(e) => e.tick,
            _ => NoteNum::NoNote,
        }
    }
    pub fn set_note(&mut self, note: NoteNum) {
        if let PhrEvt::Note(e) = self {
            e.note = note;
            //    PhrEvt::NoteList(e) => e.set_note(note),
            //    PhrEvt::BrkPtn(e) => e.set_note(note),
            //    PhrEvt::ClsPtn(e) => e.set_note(note),
            //    PhrEvt::Info(e) => e.tick = tick,
        }
    }
}

//-------------------------------------------------------------------
//      MSG_ANA
//-------------------------------------------------------------------
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct AnaBeatEvt {
    pub tick: i16,
    pub dur: i16,      // duration
    pub note: NoteNum, // highest note
    pub cnt: i16,      // same timing note number
    pub trns: TrnsType,
    // Com, Para, NoTrns,
    // Arp: -n .. +n ARP のときの Note 差分
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct AnaExpEvt {
    pub tick: i16,
    pub dur: i16,         // duration
    pub ofsnote: NoteNum, // note
    pub value: i16,
    pub atype: ExpType,
    // Noped: TYPE_BEAT の Note情報より先に置く
    // ParaRoot: note に並行移動の基本rootの値を書く(0-11)
    // Artic: value に Staccato/legato の長さを書く(1-200%)
    // Amp: value に Auto Amp の値を書く(-16..0..+16)
    // -16: pppp, -12: ppp, -8: pp, -4: p, 0: mp, +4: mf, +8: f, +12: ff, +16: fff
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnaEvt {
    Beat(AnaBeatEvt),
    Exp(AnaExpEvt),
}
impl AnaEvt {
    pub fn tick(&self) -> i16 {
        match self {
            AnaEvt::Beat(e) => e.tick,
            AnaEvt::Exp(e) => e.tick,
        }
    }
    pub fn set_tick(&mut self, tick: i16) {
        match self {
            AnaEvt::Beat(e) => e.tick = tick,
            AnaEvt::Exp(e) => e.tick = tick,
        }
    }
}
pub fn get_noped(ana: &[AnaEvt]) -> bool {
    ana.iter().any(|x| {
        if let AnaEvt::Exp(e) = x {
            e.atype == ExpType::Noped
        } else {
            false
        }
    })
}
pub fn get_para(ana: &[AnaEvt]) -> bool {
    ana.iter().any(|x| {
        if let AnaEvt::Exp(e) = x {
            e.atype == ExpType::ParaRoot
        } else {
            false
        }
    })
}
pub fn get_para_root_base(ana: &[AnaEvt]) -> i16 {
    let mut para_root_base = 0;
    ana.iter().for_each(|x| match x {
        AnaEvt::Exp(e) if e.atype == ExpType::ParaRoot => {
            para_root_base = match e.ofsnote {
                NoteNum::Ofs(n) => n,
                _ => 0,
            };
        }
        _ => (),
    });
    para_root_base
}
pub fn get_artic_rate(ana: &[AnaEvt], shorter: bool) -> i32 {
    let mut artic_rate = if shorter { 90 } else { 100 };
    ana.iter().for_each(|x| match x {
        AnaEvt::Exp(e) if e.atype == ExpType::Artic => {
            artic_rate = e.value as i32;
        }
        _ => (),
    });
    artic_rate
}
pub fn get_amp(ana: &[AnaEvt]) -> i16 {
    let mut phrase_amp = 0;
    ana.iter().for_each(|x| match x {
        AnaEvt::Exp(e) if e.atype == ExpType::Amp => {
            phrase_amp = e.value;
        }
        _ => (),
    });
    phrase_amp
}

//-------------------------------------------------------------------
//      Phrase DATA
//-------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum PhraseAs {
    #[default]
    Normal,
    Variation(usize), // 1..9:variation
}
/// 再生中に Normal のフレーズを受け取ったときの始まり方
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PhrStart {
    /// `[..]`: 今鳴っているフレーズ（ループの今の周）が終わったら、頭から
    #[default]
    LoopEnd,
    /// `[..]>`: すぐに、鳴っているループの中の位置を保って差し替える（追いかけ再生）
    Chase,
    /// oct・bpm などが変わって作り直した、入力済みのフレーズ。Chase と同じだが、
    /// 入力済みのフレーズがまだ始まっていなければ（LoopEnd・Msr で待っていれば）、始まる時点は変えない
    Resend,
    /// 小節の予定（`!msr(M)`・`@msr(M)=`）: M 小節目の頭から。鳴っているフレーズはそこで切る
    Msr(i32),
    /// 小節の予定のうち、再生を始める小節より前（か、その小節）から鳴っているはずのもの。再生を始める前に送る。
    /// 始める小節の頭より tick 前（msr 小節前）に始まっていたものとして、途中から鳴らす
    Past { tick: i32, msr: i32 },
}
/// フレーズ先頭のタイ。前のフレーズの最後の音を伸ばす
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct HeadTie {
    pub dur: i32,
    pub artic: i16,
    pub notes: Vec<u8>, // 伸ばす音の階名（オクターブを除いた 0..11）。空なら全部の音
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct PhrData {
    pub whole_tick: i16,
    /// 鳴り終わったあと、自分に戻るか（false: `//`）
    pub do_loop: bool,
    /// nobar(): 前のフレーズ（自分でも、Variation などの他のフレーズでも）が鳴り終わった直後から始まれる。
    /// false なら小節頭からだけ始まれる（前が鳴り終わったあと、最初の小節頭まで休む）。鍵盤・Violin の Normal だけ
    pub nobar: bool,
    /// フレーズ先頭のタイ。小節をまたいで続くときは、小節ごとに並べる
    pub head_ties: Vec<HeadTie>,
    pub evts: Vec<PhrEvt>,
    pub ana: Vec<AnaEvt>,
    pub vari: PhraseAs,
    pub start: PhrStart, // Normal だけで使う
    pub auftakt: i16,    // 0:no auftakt, 1..:auftakt(beat number)
    /// 入力を読んだときの 1 小節の tick。拍子を変えても、データはこの拍子で読んだまま鳴らす
    /// （弱起の長さ、ペダルのデータの小節数に使う）
    pub msr_tick: i16,
}
impl PhrData {
    pub fn empty() -> Self {
        Self {
            whole_tick: 0,
            do_loop: true,
            nobar: false,
            head_ties: Vec::new(),
            evts: Vec::new(),
            ana: Vec::new(),
            vari: PhraseAs::Normal,
            start: PhrStart::default(),
            auftakt: 0,
            msr_tick: 0,
        }
    }
}
//-------------------------------------------------------------------
//      Composition DATA
//-------------------------------------------------------------------
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct ChordEvt {
    pub tick: i16,
    pub root: i16, // root note
    pub tbl: i16,
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct VariEvt {
    pub tick: i16,
    pub vari: i16, // vari number
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct ControlEvt {
    pub tick: i16,
    pub ctrl: i16, // control number
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CmpEvt {
    Chord(ChordEvt),
    Vari(VariEvt),
    Control(ControlEvt),
}
impl CmpEvt {
    pub fn tick(&self) -> i16 {
        match self {
            CmpEvt::Chord(e) => e.tick,
            CmpEvt::Vari(e) => e.tick,
            CmpEvt::Control(e) => e.tick,
        }
    }
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct CmpData {
    pub whole_tick: i16,
    pub do_loop: bool,
    pub evts: Vec<CmpEvt>,
    // how to start
    pub measure: i16, // NOTHING: no effect, 1..:measure number
}
impl CmpData {
    pub fn empty() -> Self {
        Self {
            whole_tick: 0,
            do_loop: true,
            evts: Vec::new(),
            measure: NOTHING,
        }
    }
}

//*******************************************************************
//          Elapse Message Definition
//*******************************************************************
//  Ctrl
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgCtrl {
    Quit = -1,
    Start = -16, // 1byte msg
    Stop = -15,
    Fine = -14,          // 次の小節の頭で終了
    FineNext2Bar = -21,  // 次の小節の頭の次の小節の頭で終了
    FineNext2Beat = -22, // 次の小節の頭から２拍目で終了
    FineNext3Beat = -23, // 次の小節の頭から３拍目で終了
    FineNext4Beat = -24, // 次の小節の頭から４拍目で終了
    Panic = -13,
    Resume = -12,
    Clear = -11, // Elapse Objectの内容をクリア
    MidiReconnect = -10,
    _Flow = 100, // 100-104
    _EndFlow = 110,
}
//  Sync
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgSync {
    Part(i16),
    Left,
    Right,
    All,
}
//  小節の中の位置
/// 1 から数えた拍と、その拍の中の位置（分数）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BeatPos {
    pub beat: i16,
    pub num: i16,
    pub den: i16,
}
impl BeatPos {
    pub const TOP: Self = Self::beat(1);
    pub const fn beat(beat: i16) -> Self {
        Self {
            beat,
            num: 0,
            den: 1,
        }
    }
    pub fn tick_in_msr(&self, tick_for_beat: i32) -> i32 {
        (self.beat as i32 - 1) * tick_for_beat + tick_for_beat * self.num as i32 / self.den as i32
    }
}
//  Rit
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RitStrength {
    Nrm,
    Poco,
    Mlt,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RitAfter {
    Atmp,
    Fermata, // resume を待つ
    Fine,
    Bpm(i16),
    Hold { ms: u32, bpm: Option<i16> }, // 時間を決めた fermata
}
/// 効かせる小節（None: 次の小節）と、その中の位置
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MsrPos {
    pub msr: Option<i32>,
    pub pos: BeatPos,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgRit {
    Strength {
        strength: RitStrength,
        bar: i16,
        after: RitAfter,
        from: Option<MsrPos>, // None: 今の次の拍から
        to: Option<BeatPos>,  // 最後の小節の、終わる拍。None: 小節の終わりまで
    },
    // 現状テンポへの倍率: 90..10..0..-10..-90[%]
    Riten(i16),
    Fermata {
        at: MsrPos,
        ms: Option<u32>,
    }, // ms が None なら、resume を待つ
}
//  Set
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgSet {
    Bpm(i16),
    BpmAt(MsrPos, i16),
    Key(i16),
    Turn(i16),
    CurrentMsr(i16), // RESUME と一緒に使う
    FlowTickResolution(i16),
    FlowVelocity(i16),
    FlowStaticScale(i16),
    MidiInputCh(i16),
}
//  Effect
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgEfct {
    Dmp(i16),
    Cc70(i16),
}

//  Direct（直接演奏: PC キーボードのキーを押している間だけ鳴らす）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgDirect {
    NoteOn(i16, u8),  // part, note（key を足す前の音番号）
    NoteOff(i16, u8), // part, note（NoteOn と同じ値）
    AllOff,           // 直接演奏の音をすべて止める
}

//  ElpsMsg <- Phr *- PhrData *- PhrEvt <- NoteEvt / PedalEvt / ...
//          <- Cmp *- CmpData *- CmpEvt <- Chord / Vari / Control
#[derive(Clone, Debug)]
pub enum ElpsMsg {
    Ctrl(MsgCtrl),
    Sync(MsgSync),
    Rit(MsgRit),
    Set(MsgSet),
    Efct(MsgEfct),
    SetMeter([i16; 2]),
    SetMeterAt(i32, [i16; 2]), //  msr 小節目の頭から
    SetElasticity([i16; 2]),
    Phr(i16, PhrData),      //  Phr : part, (whole_tick,evts)
    PhrX(i16),              //  PhrX : part
    Cmp(i16, CmpData),      //  Cmp : part, (whole_tick,evts)
    CmpX(i16),              //  CmpX : part
    MIDIRx(u8, u8, u8, u8), //  status, dt1, dt2, extra
    Direct(MsgDirect),
}

//*******************************************************************
//          UI Message from Elapse thread
//*******************************************************************
#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub enum TextAttribute {
    Common,
    Answer,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteUiEv {
    pub key_num: u8,
    pub vel: u8,
    pub pt: u8,
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct PartUi {
    pub exist: bool,
    pub msr_in_loop: i32,
    pub all_msrs: i32,
    pub flow: bool,
    pub chord_name: String,
}
impl PartUi {
    pub fn default() -> Self {
        Self {
            exist: false,
            msr_in_loop: 0,
            all_msrs: 0,
            flow: false,
            chord_name: String::new(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GraphicEv {
    NoteEv(NoteUiEv),
    BeatEv(i32),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiMsg {
    NewMeasure,
    NewBeat(i32),
    BpmUi(i16, i16), // bpm, bpm_rate
    Meter(i32, i32),
    TickUi(bool, i32, i32, i32), // running, msr, beat, tick
    PartUi(usize, PartUi),       // part_num
    NoteUi(NoteUiEv),
    ChangePtn(u8),
}
//*******************************************************************
//          Command Definition
//*******************************************************************
#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub enum InputMode {
    Fixed,    // 階名のオクターブ位置は固定。絶対位置を指定
    Closer,   // +/-がない時、次の階名は近い方のオクターブを選択。遠い方を指示する場合、+/-を使う。
    Upcloser, // +/-がない時、次の階名は前の音程より上で一番近い音を選択。遠い方を指示する場合、+/-を使う。
}
