//  Created by Hasebe Masahiko on 2026/12/28.
//  Copyright (c) 2026 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use std::collections::BTreeMap;

use super::cmd_set::*;
use super::cmdparse::*;
use super::seq_stock::*;
use crate::common::lpnlib::*;
use crate::common::txt_common::*;
use crate::graphic::generative_view::GraphicMsg;

//*******************************************************************
//          小節の予定
//  `!msr(M)`（ファイルのブロック）と `@msr(M)=` で書いたものを、小節番号ごとに持ち、
//  再生に合わせて 1 小節前に送る。送る処理は LoopianCmd が行う
//*******************************************************************
/// フレーズを読むときの条件。予定に入れたときに、書いた順にたどって決める
#[derive(Debug, Clone, PartialEq)]
struct InputCtx {
    part: usize,
    meter: InputMeter,
    input_mode: InputMode,
    cluster: String,
}
#[derive(Debug, Clone)]
enum SchedCmd {
    /// `!msr(M)` のブロックの 1 行
    Line(String),
    /// `@msr(M)=[..]`（`]+` でつないだものは、つないだあと）
    Phrase(Vec<String>),
}
#[derive(Debug, Clone)]
struct SchedItem {
    cmd: SchedCmd,
    ctx: InputCtx,
    from_file: bool,
}
impl SchedItem {
    fn text(&self, msr: i32) -> String {
        match &self.cmd {
            SchedCmd::Line(txt) => txt.clone(),
            SchedCmd::Phrase(tokens) => format!("@msr({msr})={}", tokens.join(".")),
        }
    }
}
/// 1 小節分を、2 回に分けて送る
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// フレーズの部分: 前の小節に入ったらすぐ
    Phrase,
    /// 残り: その小節の直前
    Rest,
}
/// 行の種類
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineKind {
    /// Stage::Phrase で送る
    Phrase,
    /// Stage::Rest で送る
    Rest,
    /// `set.oct`・`set.key`: 続くフレーズの読み方は Stage::Phrase で変え、残りを Stage::Rest で送る
    Octave,
    /// Stage::Rest で送る。その時に一度だけ働くもの（`rit`、`fine` など）。
    /// 途中の小節から再生を始めるとき、前の小節のものは送らない
    Moment,
}
fn line_kind(tokens: &[String]) -> LineKind {
    let second = tokens.get(1).map_or("", |t| t.as_str());
    match classify_cmd(tokens) {
        CmdKind::Bracket | CmdKind::Brace | CmdKind::PartSelect | CmdKind::At => LineKind::Phrase,
        CmdKind::PartWithPayload(_) if second.starts_with(['[', '{']) => LineKind::Phrase,
        CmdKind::TogglePlay => LineKind::Moment,
        CmdKind::OneWord | CmdKind::MultiWord => match tokens[0].as_str() {
            "set" => match second.split('(').next().unwrap_or("") {
                "meter" | "beat" | "input" => LineKind::Phrase,
                "oct" | "key" => LineKind::Octave,
                "msr" => LineKind::Moment,
                _ => LineKind::Rest,
            },
            "clear" if detect_part(second).is_some() => LineKind::Phrase,
            "clear" if second == "env" => LineKind::Rest,
            "graph" | "effect" => LineKind::Rest,
            _ => LineKind::Moment,
        },
        _ => LineKind::Rest,
    }
}
/// 今の状態そのものを変える行（フレーズを読む条件を変えるもの）か
fn is_ctx_line(tokens: &[String]) -> bool {
    match classify_cmd(tokens) {
        CmdKind::PartSelect => true,
        CmdKind::At => tokens[0].starts_with("@c="),
        CmdKind::MultiWord => tokens[0] == "set" && line_kind(tokens) == LineKind::Phrase,
        _ => false,
    }
}
fn is_msr_phrase(line: &str) -> bool {
    line.starts_with("@msr")
}

#[derive(Default)]
pub struct MsrSchedule {
    items: BTreeMap<i32, Vec<SchedItem>>,
    sent_phrase: i32, // この小節まで、Stage::Phrase を送った
    sent_rest: i32,   // この小節まで、Stage::Rest を送った
}
impl MsrSchedule {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    pub fn clear(&mut self) {
        self.items.clear();
    }
    fn remove_file_items(&mut self) {
        self.items.retain(|_, v| {
            v.retain(|item| !item.from_file);
            !v.is_empty()
        });
    }
    /// 1 より前の小節は、最初の小節とみなす
    fn put(&mut self, msr: i32, item: SchedItem) {
        let list = self.items.entry(msr.max(1)).or_default();
        if matches!(item.cmd, SchedCmd::Phrase(_)) {
            // 同じ小節・同じパートの `@msr(M)=` は置き換える
            list.retain(|i| !matches!(i.cmd, SchedCmd::Phrase(_)) || i.ctx.part != item.ctx.part);
        }
        list.push(item);
    }
    /// from 小節目から to 小節目まで（to を含む）の予定
    fn range(&self, from: i32, to: i32) -> Vec<(i32, Vec<SchedItem>)> {
        if from > to {
            return Vec::new();
        }
        self.items
            .range(from..=to)
            .map(|(msr, v)| (*msr, v.clone()))
            .collect()
    }
    fn set_sent(&mut self, msr: i32) {
        self.sent_phrase = msr;
        self.sent_rest = msr;
    }
}

/// 予定の実行中に、フレーズなどに付ける始まり方
#[derive(Debug, Clone, Copy)]
pub struct SchedStart {
    pub msr: i32,
    pub start: PhrStart,
}

/// 予定を送った結果。InputText が画面と履歴に出す
pub enum SchedReply {
    Line(String, GraphicMsg),
    /// 画面に出さないもの（途中の小節から始めるときの、前の小節の分）
    Graphic(GraphicMsg),
    Transferred(i32),
    Error(String),
}

/// UiMsg から分かる、演奏の今の位置
#[derive(Default)]
pub struct PlayPos {
    playing: bool,
    msr: i32,
    tick: i32,
    tick_for_onemsr: i32,
    tick_for_beat: i32,
    /// 再生を始めた小節。演奏側が始めたと分かるまでは、前の再生の位置が届くことがあるので使わない
    wait_start: Option<i32>,
}
impl PlayPos {
    /// 再生中なら、今の小節
    fn crnt_msr(&self) -> Option<i32> {
        (self.playing && self.wait_start.is_none()).then_some(self.msr)
    }
}

/// 予定を送る前の状態。予定で上書きしたフレーズや拍子を、もう一度再生を始めるときに戻す
pub struct BaseState {
    dtstk: SeqDataStock,
    input_part: usize,
    indicator_key_stock: String,
}

impl LoopianCmd {
    /// 残りの行（Stage::Rest）を、小節の終わりの何 tick 前に送るか
    const REST_TICK: i32 = 240;

    //---------------------------------------------------------------
    //      書き込み
    //---------------------------------------------------------------
    /// ファイルの予定を入れ替え始める。このあと、最初の `!msr` より前の行を実行し、finish_loading() を呼ぶ
    pub fn begin_loading(&mut self) {
        self.schedule.remove_file_items();
        self.loading = true;
    }
    /// `!msr(M)` のブロックを、予定に入れる
    pub fn finish_loading(&mut self, blocks: Vec<(i32, Vec<String>)>) {
        self.loading = false;
        let mut ctx = match &self.base {
            Some(base) => Self::ctx_of(&base.dtstk, base.input_part),
            None => Self::ctx_of(&self.dtstk, self.input_part),
        };
        let mut pending: Option<PendingPhrase> = None; // `@msr(M)=[..]+` の続きを待っている
        for (msr, lines) in blocks {
            for line in lines {
                let tokens = tokenize_cmd(&line);
                let is_bracket = matches!(classify_cmd(&tokens), CmdKind::Bracket);
                if is_msr_phrase(&line) || (pending.is_some() && is_bracket) {
                    if let Err(e) = self.put_msr_line(&line, &ctx, &mut pending) {
                        let text = format!("{line}: {}", cmd_error_to_text(&e));
                        self.replies.push(SchedReply::Error(text));
                    }
                    continue;
                }
                Self::follow_ctx(&mut ctx, &tokens);
                let item = SchedItem {
                    cmd: SchedCmd::Line(line),
                    ctx: ctx.clone(),
                    from_file: true,
                };
                self.schedule.put(msr, item);
            }
        }
        // 再生中なら、次の小節の分から送る
        self.schedule.set_sent(self.play_pos.msr);
    }
    /// ブロックの中の `@msr(M)=` の行と、`]+` の続きの行
    fn put_msr_line(
        &mut self,
        line: &str,
        ctx: &InputCtx,
        pending: &mut Option<PendingPhrase>,
    ) -> Result<(), CmdError> {
        let explicit = is_msr_phrase(line);
        let (msr, txt) = if explicit {
            let (head, txt) = line.split_once('=').ok_or(CmdError::UnknownCommand)?;
            (msr_number(head), txt)
        } else {
            (1, line) // 宛先は、つなぐ前の行で決まっている
        };
        let mut tokens = tokenize_cmd(txt);
        if take_chase_mark(&mut tokens).map_err(CmdError::Phrase)? {
            return Err(CmdError::Phrase(PhraseCmdError::ChaseNotAllowed));
        }
        match resolve_or_buffer(pending, explicit, PhraseDest::Msr(ctx.part, msr), tokens) {
            PendingResult::Resolved(PhraseDest::Msr(part, msr), combined) => {
                let mut ctx = ctx.clone();
                ctx.part = part;
                self.in_ctx(&ctx, |cmd| cmd.dtstk.check_auftakt(&combined))
                    .map_err(CmdError::Phrase)?;
                let item = SchedItem {
                    cmd: SchedCmd::Phrase(combined),
                    ctx,
                    from_file: true,
                };
                self.schedule.put(msr, item);
                Ok(())
            }
            PendingResult::Mismatch => Err(CmdError::Phrase(PhraseCmdError::PendingMismatch)),
            _ => Ok(()),
        }
    }
    /// 手で入力した（ファイルの先頭の行を含む）`@msr(M)=` を、予定に入れる
    pub fn put_msr_phrase(
        &mut self,
        part: usize,
        msr: i32,
        tokens: Vec<String>,
    ) -> Result<(), CmdError> {
        self.dtstk
            .check_auftakt(&tokens)
            .map_err(CmdError::Phrase)?;
        if self.mirroring {
            return Ok(());
        }
        let msr = msr.max(1);
        let item = SchedItem {
            cmd: SchedCmd::Phrase(tokens),
            ctx: Self::ctx_of(&self.dtstk, part),
            from_file: self.loading,
        };
        self.schedule.put(msr, item.clone());
        // 次の小節の分をもう送っていれば、その場で送る
        if self.play_pos.crnt_msr().is_some_and(|m| msr == m + 1)
            && msr <= self.schedule.sent_phrase
        {
            self.ensure_base();
            self.run_item(msr, &item, Stage::Phrase, PhrStart::Msr(msr), false);
        }
        Ok(())
    }
    fn ctx_of(dtstk: &SeqDataStock, part: usize) -> InputCtx {
        InputCtx {
            part,
            meter: dtstk.meter,
            input_mode: dtstk.input_mode,
            cluster: dtstk.cluster_memory.clone(),
        }
    }
    /// 条件を変える行なら、ctx に反映する
    fn follow_ctx(ctx: &mut InputCtx, tokens: &[String]) {
        if !is_ctx_line(tokens) {
            return;
        }
        if let Some(part) = detect_part(&tokens[0]) {
            ctx.part = part;
        } else if tokens[0].starts_with("@c=") {
            ctx.cluster = tokens.join(".")[3..].to_string();
        } else {
            match SetCommand::parse(&tokens[1]) {
                Ok(SetCommand::Meter(n, d)) => ctx.meter = InputMeter::new(n, d),
                Ok(SetCommand::Input(prm)) => {
                    if let Some(mode) = parse_input_mode(&prm) {
                        ctx.input_mode = mode;
                    }
                }
                _ => (),
            }
        }
    }

    //---------------------------------------------------------------
    //      送り出し
    //---------------------------------------------------------------
    /// 演奏側から届いた今の位置を覚える
    pub fn update_play_pos(&mut self, msg: &UiMsg) {
        let pos = &mut self.play_pos;
        match msg {
            UiMsg::Meter(n, d) => {
                pos.tick_for_beat = DEFAULT_TICK_FOR_ONE_MEASURE / d;
                pos.tick_for_onemsr = pos.tick_for_beat * n;
            }
            UiMsg::TickUi(playing, msr, beat, tick) => {
                pos.playing = *playing;
                pos.msr = *msr;
                pos.tick = (beat - 1) * pos.tick_for_beat + tick;
                if *playing && pos.wait_start.is_some_and(|s| *msr == s || *msr == s + 1) {
                    pos.wait_start = None;
                }
            }
            _ => (),
        }
    }
    /// 再生中、次の小節の予定を送る。定期的に呼ぶ
    pub fn poll_schedule(&mut self) {
        let Some(crnt) = self.play_pos.crnt_msr() else {
            return;
        };
        if self.schedule.is_empty() {
            return;
        }
        let near_end = self.play_pos.tick_for_onemsr - self.play_pos.tick < Self::REST_TICK;
        let phrase_to = crnt + 1;
        let rest_to = if near_end { crnt + 1 } else { crnt };
        for (msr, items) in self.schedule.range(self.schedule.sent_rest + 1, phrase_to) {
            self.ensure_base();
            let start = PhrStart::Msr(msr);
            if msr > self.schedule.sent_phrase {
                for item in items.iter() {
                    self.run_item(msr, item, Stage::Phrase, start, true);
                }
                self.replies.push(SchedReply::Transferred(msr));
            }
            if msr <= rest_to {
                self.resend_octave();
                for item in items.iter() {
                    self.run_item(msr, item, Stage::Rest, start, true);
                }
            }
            if self.schedule.is_empty() {
                return; // 予定の中の clear で消えた
            }
        }
        self.schedule.sent_phrase = self.schedule.sent_phrase.max(phrase_to);
        self.schedule.sent_rest = self.schedule.sent_rest.max(rest_to);
    }
    /// msr 小節目から再生を始める
    pub fn start_play(&mut self, msr: i32, resume: bool) {
        let ctrl = if resume {
            MsgCtrl::Resume
        } else {
            MsgCtrl::Start
        };
        let scheduled = !self.schedule.is_empty() || self.base.is_some();
        let restored = self.restore_base();
        let moments = self.prepare_start(msr, restored);
        if scheduled && resume {
            // 予定を送った小節と、始まる小節が食い違わないようにする
            self.sndr
                .send_msg_to_elapse(ElpsMsg::Set(MsgSet::CurrentMsr(msr as i16)));
        }
        self.sndr.send_msg_to_elapse(ElpsMsg::Ctrl(ctrl));
        self.during_play = true;
        self.next_msr = None;
        self.play_pos.wait_start = Some(msr);
        for item in moments {
            self.run_item(msr, &item, Stage::Rest, PhrStart::Msr(msr), true);
        }
    }
    /// 再生を始める前に、始まる小節の予定をすべて送る。
    /// 前の小節の予定も、その小節から鳴らしてきたのと同じになるように送る。
    /// 予定を送る前のフレーズは、予定があれば 1 小節目から、なければ始まる小節から鳴り始めたものとする。
    /// 再生を始めてから送るもの（`rit` など）を返す
    fn prepare_start(&mut self, start_msr: i32, restored: bool) -> Vec<SchedItem> {
        self.schedule.set_sent(start_msr);
        let list = self.schedule.range(1, start_msr);
        // 各小節の頭から、始まる小節の頭までの tick 数
        let mut meters: Vec<(i32, i32)> = vec![(1, self.dtstk.meter.tick_for_onemsr)];
        for (msr, items) in list.iter() {
            if let Some(m) = items.iter().rev().find_map(|i| match &i.cmd {
                SchedCmd::Line(txt) if is_meter_line(txt) => Some(i.ctx.meter),
                _ => None,
            }) {
                meters.push((*msr, m.tick_for_onemsr));
            }
        }
        let past_tick = |from: i32| -> i32 {
            (from..start_msr)
                .map(|m| {
                    meters
                        .iter()
                        .rev()
                        .find(|(s, _)| *s <= m)
                        .map_or(0, |x| x.1)
                })
                .sum()
        };
        if start_msr > 1 && !self.schedule.is_empty() {
            let start = PhrStart::Past {
                tick: past_tick(1),
                msr: start_msr - 1,
            };
            self.send_state(start, Some(1));
        } else if restored {
            self.send_state(PhrStart::default(), None);
        }
        if !list.is_empty() {
            self.ensure_base();
        }
        let mut moments = Vec::new();
        for (msr, items) in list.iter() {
            let show = *msr == start_msr;
            let start = PhrStart::Past {
                tick: past_tick(*msr),
                msr: start_msr - msr,
            };
            for item in items.iter() {
                self.run_item(*msr, item, Stage::Phrase, start, show);
            }
            self.resend_octave();
            for item in items.iter() {
                if !Self::is_moment(item) {
                    self.run_item(*msr, item, Stage::Rest, start, show);
                } else if show {
                    moments.push(item.clone());
                } else {
                    self.apply_past_tempo(item);
                }
            }
        }
        if list.last().is_some_and(|(msr, _)| *msr == start_msr) {
            self.replies.push(SchedReply::Transferred(start_msr));
        }
        moments
    }
    fn is_moment(item: &SchedItem) -> bool {
        matches!(&item.cmd, SchedCmd::Line(txt) if line_kind(&tokenize_cmd(txt)) == LineKind::Moment)
    }
    /// 前の小節の `rit...bpm(N)` は、rit. のあとのテンポだけを反映する
    fn apply_past_tempo(&mut self, item: &SchedItem) {
        let SchedCmd::Line(txt) = &item.cmd else {
            return;
        };
        let tokens = tokenize_cmd(txt);
        if tokens[0] == "rit"
            && let Some(bpm) = tokens.iter().find_map(|t| {
                separate_cmnd_and_str(t)
                    .filter(|(cmd, _)| *cmd == "bpm")
                    .and_then(|(_, prm)| prm.parse::<i16>().ok())
            })
        {
            self.change_bpm(bpm);
        }
    }
    /// 予定の 1 行を実行する（stage で送るものでなければ、何もしない）
    fn run_item(&mut self, msr: i32, item: &SchedItem, stage: Stage, start: PhrStart, show: bool) {
        self.sched_start = Some(SchedStart { msr, start });
        let result = match &item.cmd {
            SchedCmd::Phrase(tokens) => (stage == Stage::Phrase).then(|| {
                let part = item.ctx.part;
                self.in_ctx(&item.ctx, |cmd| {
                    cmd.apply_resolved_phrase(part, PhraseAs::Normal, start, tokens.clone())
                })
                .map(|_| GraphicMsg::NoMsg)
            }),
            SchedCmd::Line(txt) => self.run_line(txt, &item.ctx, stage),
        };
        self.sched_start = None;
        let text = item.text(msr);
        match result {
            Some(Ok(graphic)) if show => self.replies.push(SchedReply::Line(text, graphic)),
            Some(Ok(graphic)) => self.replies.push(SchedReply::Graphic(graphic)),
            Some(Err(e)) => {
                let text = format!("{text}: {}", cmd_error_to_text(&e));
                self.replies.push(SchedReply::Error(text));
            }
            None => (),
        }
    }
    fn run_line(
        &mut self,
        txt: &str,
        ctx: &InputCtx,
        stage: Stage,
    ) -> Option<Result<GraphicMsg, CmdError>> {
        let tokens = tokenize_cmd(txt);
        let kind = line_kind(&tokens);
        if kind == LineKind::Octave {
            let set = SetCommand::parse(&tokens[1]);
            if stage == Stage::Phrase {
                let oct = match &set {
                    Ok(SetCommand::Oct(prm)) => prm.parse::<i32>().ok(),
                    Ok(SetCommand::Key(prm)) => parse_key(prm).map(|k| k.1).filter(|o| *o != 0),
                    _ => None,
                };
                if let Some(oct) = oct
                    && self
                        .dtstk
                        .change_oct(oct, matches!(set, Ok(SetCommand::Oct(_))), ctx.part)
                {
                    self.oct_changed.push(ctx.part);
                }
                return None;
            } else if matches!(set, Ok(SetCommand::Oct(_))) {
                return Some(Ok(GraphicMsg::NoMsg)); // 送り直しは resend_octave() で済んでいる
            }
        } else if (kind == LineKind::Phrase) != (stage == Stage::Phrase) {
            return None;
        }
        let run = |cmd: &mut Self| match cmd.execute_command(txt) {
            Ok(reply) => Ok(reply.graphic),
            Err(e) => Err(e),
        };
        Some(if is_ctx_line(&tokens) {
            run(self)
        } else {
            self.in_ctx(ctx, run)
        })
    }
    /// オクターブを変えたパートの、鳴っているフレーズを送り直す
    fn resend_octave(&mut self) {
        for part in std::mem::take(&mut self.oct_changed) {
            self.sndr.send_all_vari_and_phrase(part, &self.dtstk);
        }
    }
    /// ctx の条件で f を実行し、条件と、入力の途中（`]+`）のフレーズを元に戻す
    fn in_ctx<R>(&mut self, ctx: &InputCtx, f: impl FnOnce(&mut Self) -> R) -> R {
        let saved = Self::ctx_of(&self.dtstk, self.input_part);
        self.set_ctx(ctx.clone());
        std::mem::swap(&mut self.dtstk.pending, &mut self.sched_pending);
        let rtn = f(self);
        std::mem::swap(&mut self.dtstk.pending, &mut self.sched_pending);
        self.set_ctx(saved);
        rtn
    }
    fn set_ctx(&mut self, ctx: InputCtx) {
        self.input_part = ctx.part;
        self.dtstk.meter = ctx.meter;
        self.dtstk.input_mode = ctx.input_mode;
        self.dtstk.cluster_memory = ctx.cluster;
    }

    //---------------------------------------------------------------
    //      予定を送る前の状態
    //---------------------------------------------------------------
    /// 予定を送る前の状態を、まだ覚えていなければ覚える
    fn ensure_base(&mut self) {
        if self.base.is_none() {
            self.base = Some(BaseState {
                dtstk: self.dtstk.clone(),
                input_part: self.input_part,
                indicator_key_stock: self.indicator_key_stock.clone(),
            });
        }
    }
    /// 予定を送る前の状態に戻す（演奏側には send_state() で送る）。戻すものがなければ false
    fn restore_base(&mut self) -> bool {
        let Some(base) = self.base.take() else {
            return false;
        };
        self.dtstk = base.dtstk;
        self.input_part = base.input_part;
        self.indicator_key_stock = base.indicator_key_stock;
        self.oct_changed.clear();
        self.sched_pending = None;
        true
    }
    /// 今の状態を、すべて演奏側に送る（再生していないときに呼ぶ）
    /// start, cmps_msr: フレーズと composition の始まり方
    fn send_state(&self, start: PhrStart, cmps_msr: Option<i32>) {
        let gdt = &self.dtstk;
        self.sndr
            .send_msg_to_elapse(ElpsMsg::Set(MsgSet::Bpm(gdt.get_bpm())));
        if let Some((key, _)) = parse_key(&self.indicator_key_stock) {
            self.sndr
                .send_msg_to_elapse(ElpsMsg::Set(MsgSet::Key(key as i16)));
        }
        self.sndr
            .send_msg_to_elapse(ElpsMsg::SetMeter(gdt.meter.to_meter()));
        for part in (0..MAX_KBD_PART).chain(VIOLIN1..=VIOLIN2) {
            self.sndr.clear_phrase_to_elapse(part);
            self.sndr.send_composition_to_elapse(part, cmps_msr, gdt);
            self.sndr.send_part_to_elapse(part, start, gdt);
        }
        self.sndr
            .send_composition_to_elapse(FLOW_PART, cmps_msr, gdt);
        for part in DAMPER_PART..=SHIFT_PART {
            self.sndr.send_pedal_to_elapse(part, start, gdt);
        }
    }
    /// 手入力は、予定を送る前の状態にも反映する。
    /// （もう一度再生を始めたときに、手で変えたことが元に戻らないように）
    pub fn mirror_to_base(&mut self, input_text: &str) {
        let tokens = tokenize_cmd(input_text);
        let kind = line_kind(&tokens);
        let to_state = matches!(kind, LineKind::Phrase | LineKind::Octave)
            || input_text.starts_with("set.bpm")
            || input_text == "clear.env";
        if !to_state || self.base.is_none() {
            return;
        }
        self.swap_base();
        self.mirroring = true;
        self.sndr.set_muted(true);
        let _ = self.execute_command(input_text);
        self.sndr.set_muted(false);
        self.mirroring = false;
        self.swap_base();
    }
    fn swap_base(&mut self) {
        if let Some(base) = &mut self.base {
            std::mem::swap(&mut self.dtstk, &mut base.dtstk);
            std::mem::swap(&mut self.input_part, &mut base.input_part);
            std::mem::swap(&mut self.indicator_key_stock, &mut base.indicator_key_stock);
        }
    }
    /// 予定と、予定を送る前の状態を消す
    pub fn clear_schedule(&mut self) {
        self.schedule.clear();
        self.base = None;
        self.oct_changed.clear();
        self.sched_pending = None;
    }
    pub fn has_base(&self) -> bool {
        self.base.is_some()
    }
    pub fn take_replies(&mut self) -> Vec<SchedReply> {
        std::mem::take(&mut self.replies)
    }
    /// resume で始まる小節（`set.msr`・`!msr` で指定した小節か、最後に止めた小節）
    pub fn resume_msr(&self) -> i32 {
        self.next_msr.unwrap_or(self.play_pos.msr).max(1)
    }
}
fn is_meter_line(txt: &str) -> bool {
    txt.starts_with("set.meter(") || txt.starts_with("set.beat(")
}
/// `@msr(M)` の M。書かれていなければ 1
pub fn msr_number(txt: &str) -> i32 {
    extract_number_from_parentheses(txt).map_or(1, |m| m as i32)
}
