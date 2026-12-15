//  Created by Hasebe Masahiko on 2024/11/02.
//  Copyright (c) 2024 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use arboard::Clipboard;
use nannou::prelude::*;
use std::sync::mpsc;

use super::cmdparse::*;
use super::direct_play::DirectPlay;
use crate::common::lpnlib::*;
use crate::common::txt_common::*;
use crate::file::cnv_file;
use crate::file::history::*;
use crate::file::load_session::*;
use crate::graphic::generative_view::GraphicMsg;
use crate::graphic::guiev::GuiEv;
// return msg from command receiving job
pub struct CmndRtn(pub String, pub GraphicMsg);

/// キーボードからの入力（Bevy の KeyboardInput・WindowFocused から作る）
#[derive(Debug, Clone)]
pub enum KeyInput {
    /// 押されたキーと、そのキーで入力された文字、キーリピートか
    Pressed(KeyCode, Option<String>, bool),
    /// 離されたキー
    Released(KeyCode),
    /// window がアクティブでなくなった（キーを離したイベントが来ないことがある）
    FocusLost,
}

//*******************************************************************
//      Input Text from Keyboard
//*******************************************************************
pub struct InputText {
    input_text: String,
    input_locate: usize,
    history_cnt: usize,
    scroll_lines: Vec<(TextAttribute, String, String)>,
    history: History, // 履歴管理モジュール
    load_session: LoadSession,
    cmd: LoopianCmd, // コマンド処理モジュール
    shift_pressed: bool,
    ctrl_pressed: bool,
    just_after_hokan: bool,
    riten_sent: bool,
    direct: DirectPlay,
}
impl InputText {
    //const CURSOR_MAX_VISIBLE_LOCATE: usize = 65;
    const COMMAND_INPUT_REST_TICK: i32 = 240;

    pub fn new(msg_hndr: mpsc::Sender<ElpsMsg>) -> Self {
        Self {
            input_text: "".to_string(),
            input_locate: 0,
            history_cnt: 0,
            scroll_lines: vec![],
            history: History::new(),
            load_session: LoadSession::new(),
            cmd: LoopianCmd::new(msg_hndr),
            shift_pressed: false,
            ctrl_pressed: false,
            just_after_hokan: false,
            riten_sent: false,
            direct: DirectPlay::new(),
        }
    }
    pub fn get_history_locate(&self) -> usize {
        self.history_cnt
    }
    pub fn gen_log(&mut self, num: usize, fname: String) {
        self.history.gen_log(num, fname);
    }
    pub fn get_input_part(&self) -> usize {
        self.cmd.get_input_part()
    }
    pub fn is_direct_mode(&self) -> bool {
        self.direct.is_active()
    }
    pub fn get_indicator_key_stock(&self) -> String {
        self.cmd.get_indicator_key_stock()
    }
    /// ElapseStack からの UiMsg を見て、実際の再生状態を cmd に反映する
    pub fn sync_during_play(&mut self, msg: &UiMsg) {
        if let UiMsg::TickUi(playing, ..) = msg {
            self.cmd.set_during_play(*playing);
        }
    }
    pub fn put_and_get_responce(&mut self, input_text: &str) -> Option<CmndRtn> {
        self.cmd.put_and_get_responce(input_text)
    }
    pub fn get_scroll_lines(&self) -> &Vec<(TextAttribute, String, String)> {
        &self.scroll_lines
    }
    pub fn get_input_text(
        &self,
        max_width_px: f32,
        char_width_px: f32,
    ) -> (Vec<String>, f32, usize) {
        // 折り返し優先文字
        const PREF_BREAK: &[char] = &[',', '.', ')'];

        let mut lines = Vec::new();
        let mut current = String::new();
        let mut last_break_idx: Option<usize> = None;
        let mut width = 0.0;

        for ch in self.input_text.chars() {
            let w = char_width_px;
            // 折り返し候補を記録
            if ch.is_whitespace() || PREF_BREAK.contains(&ch) {
                last_break_idx = Some(current.len());
            }
            // この文字を入れるとオーバー？
            if width + w > max_width_px && !current.is_empty() {
                let cut = last_break_idx.unwrap_or(current.len());
                let (push_part, remain_part) = current.split_at(cut);
                lines.push(push_part.trim_end().to_string());

                // 残りを次行に回す（必要ならリーダーを付与）
                let mut next = String::new();
                next.push_str(remain_part.trim_start());

                current = next;
                width = current.len() as f32 * char_width_px;
                last_break_idx = None;
            }

            current.push(ch);
            width += w;
        }

        if !current.is_empty() {
            lines.push(current);
        }

        let each_len = lines.iter().map(|line| line.len()).collect::<Vec<_>>();
        let mut cursor_locate = self.input_locate;
        let mut cursor_line = 0;
        while cursor_line < each_len.len() && cursor_locate > each_len[cursor_line] {
            cursor_locate -= each_len[cursor_line];
            cursor_line += 1;
        }
        (lines, cursor_locate as f32, cursor_line)
    }
    #[cfg(feature = "raspi")]
    pub fn send_reconnect(&self) {
        self.cmd.send_reconnect();
    }
    //*******************************************************************
    //          Window/Key Event
    //*******************************************************************
    /// キー入力イベントの処理
    /// 押されたキーの処理のあと、そのキーで入力された文字を処理する（nannou 0.19 の順番と同じ）
    pub fn key_input(&mut self, input: KeyInput, graphmsg: &mut Vec<GraphicMsg>) {
        match input {
            KeyInput::Pressed(key, text, repeat) => {
                self.key_pressed(&key, repeat, graphmsg);
                if let Some(text) = text {
                    for c in text.chars() {
                        // 制御文字（例: バックスペース）を除外
                        if self.exclusion_condition(&c) {
                            self.input_letter(&c);
                        }
                    }
                }
            }
            KeyInput::Released(key) => {
                self.key_released(&key);
            }
            KeyInput::FocusLost => {
                self.focus_lost();
            }
        }
    }
    fn key_pressed(&mut self, key: &KeyCode, repeat: bool, graphmsg: &mut Vec<GraphicMsg>) {
        self.direct.oct_key(key, true);
        if self.direct.is_active() {
            self.key_pressed_in_direct_mode(key, repeat);
            return;
        }
        match key {
            &KeyCode::ShiftLeft | &KeyCode::ShiftRight => {
                self.shift_pressed = true;
            }
            &KeyCode::ControlLeft => {
                self.ctrl_pressed = true;
            }
            &KeyCode::Enter => {
                self.pressed_enter(graphmsg);
            }
            &KeyCode::KeyV => {
                // for ctrl+V
                if self.ctrl_pressed
                    && let Ok(mut clipboard) = Clipboard::new()
                    && let Ok(clip_text) = clipboard.get_text()
                {
                    // カーソル位置に挿入し、カーソルを貼り付けた文字列の後ろへ進める
                    let clip_text = only_ascii(&clip_text);
                    self.input_text.insert_str(self.input_locate, &clip_text);
                    self.input_locate += clip_text.len();
                    self.just_after_hokan = false;
                }
            }
            &KeyCode::Backspace => {
                if self.input_locate > 0 {
                    self.input_locate -= 1;
                    self.input_text.remove(self.input_locate);
                    if self.just_after_hokan {
                        self.input_text.remove(self.input_locate);
                    }
                }
            }
            &KeyCode::ArrowLeft => {
                if self.shift_pressed {
                    self.input_locate = 0;
                } else if self.input_locate > 0 {
                    self.input_locate -= 1;
                }
            }
            &KeyCode::ArrowRight => {
                let maxlen = self.input_text.chars().count();
                if self.shift_pressed {
                    self.input_locate = maxlen;
                } else {
                    self.input_locate += 1;
                }
                if self.input_locate > maxlen {
                    self.input_locate = maxlen;
                }
            }
            &KeyCode::ArrowUp => {
                if self.input_locate == 0 {
                    if let Some(txt) = self.history.arrow_up() {
                        self.input_text = only_ascii(&txt.0);
                        self.history_cnt = txt.1;
                    }
                    self.input_locate = 0;
                }
            }
            &KeyCode::ArrowDown => {
                if self.input_locate == 0 {
                    if let Some(txt) = self.history.arrow_down() {
                        self.input_text = only_ascii(&txt.0);
                        self.history_cnt = txt.1;
                    }
                    self.input_locate = 0;
                }
            }
            &KeyCode::Digit1
            | &KeyCode::Digit2
            | &KeyCode::Digit3
            | &KeyCode::Digit4
            | &KeyCode::Digit5
            | &KeyCode::Digit6
            | &KeyCode::Digit7
            | &KeyCode::Digit8
            | &KeyCode::Digit9 => {
                self.ctrl_digit_pressed(key);
            }
            &KeyCode::ControlRight => {}
            &KeyCode::AltLeft => {}
            &KeyCode::AltRight => {}
            &KeyCode::SuperLeft => {}
            &KeyCode::SuperRight => {}
            &KeyCode::Space if self.shift_pressed => {
                graphmsg.push(GraphicMsg::TextVisibleCtrl);
            }
            _ => {}
        }
        self.just_after_hokan = false;
    }
    /// 直接演奏モードの中で押されたキー
    /// 音のキー・Q・I・Esc・ctrl+数字 のほかは何もしない
    fn key_pressed_in_direct_mode(&mut self, key: &KeyCode, repeat: bool) {
        match key {
            &KeyCode::Escape => {
                if let Some(msg) = self.direct.exit() {
                    self.cmd.sndr.send_msg_to_elapse(ElpsMsg::Direct(msg));
                }
            }
            &KeyCode::ControlLeft => {
                self.ctrl_pressed = true;
            }
            &KeyCode::ShiftLeft | &KeyCode::ShiftRight => {
                self.shift_pressed = true;
            }
            &KeyCode::Digit1
            | &KeyCode::Digit2
            | &KeyCode::Digit3
            | &KeyCode::Digit4
            | &KeyCode::Digit5
            | &KeyCode::Digit6
            | &KeyCode::Digit7
            | &KeyCode::Digit8
            | &KeyCode::Digit9 => {
                self.ctrl_digit_pressed(key);
            }
            _ => {
                // キーリピートは無視する
                if !repeat {
                    let part = self.cmd.get_input_part();
                    let base_note = self.cmd.get_input_base_note();
                    if let Some(msg) = self.direct.note_key_pressed(key, part, base_note) {
                        self.cmd.sndr.send_msg_to_elapse(ElpsMsg::Direct(msg));
                    }
                }
            }
        }
    }
    /// ctrl+数字: 押している間だけテンポを (数字×10)% 遅くする
    fn ctrl_digit_pressed(&mut self, key: &KeyCode) {
        if !self.ctrl_pressed {
            return;
        }
        let num = match key {
            KeyCode::Digit1 => 1,
            KeyCode::Digit2 => 2,
            KeyCode::Digit3 => 3,
            KeyCode::Digit4 => 4,
            KeyCode::Digit5 => 5,
            KeyCode::Digit6 => 6,
            KeyCode::Digit7 => 7,
            KeyCode::Digit8 => 8,
            KeyCode::Digit9 => 9,
            _ => 0,
        };
        if num > 0 {
            self.cmd.set_riten(num * -10);
            self.riten_sent = true;
        }
    }
    fn key_released(&mut self, key: &KeyCode) {
        self.direct.oct_key(key, false);
        if let Some(msg) = self.direct.note_key_released(key) {
            self.cmd.sndr.send_msg_to_elapse(ElpsMsg::Direct(msg));
        }
        match key {
            &KeyCode::ShiftLeft | &KeyCode::ShiftRight => {
                self.shift_pressed = false;
            }
            &KeyCode::Digit1
            | &KeyCode::Digit2
            | &KeyCode::Digit3
            | &KeyCode::Digit4
            | &KeyCode::Digit5
            | &KeyCode::Digit6
            | &KeyCode::Digit7
            | &KeyCode::Digit8
            | &KeyCode::Digit9 => {
                if self.riten_sent {
                    self.cmd.set_riten(0); // Normal
                    self.riten_sent = false;
                }
            }
            _ => {
                // カーソルKeyに使うと Ctrl Released が反応しないため
                // （Karabiner で ctrl+H/J/K/L を矢印キーに変えているとき、ctrl の押下・解放がずれる）
                self.ctrl_pressed = false;
            }
        }
    }
    /// window がアクティブでなくなった
    /// 他のアプリへの切り替えなどでは、キーを離したイベントが来ないため、
    /// 押しているキーをすべて離したことにする（直接演奏の音も止める。モードはそのまま）
    fn focus_lost(&mut self) {
        self.shift_pressed = false;
        self.ctrl_pressed = false;
        let msg = self.direct.focus_lost();
        self.cmd.sndr.send_msg_to_elapse(ElpsMsg::Direct(msg));
        if self.riten_sent {
            self.cmd.set_riten(0); // Normal
            self.riten_sent = false;
        }
    }
    fn exclusion_condition(&self, c: &char) -> bool {
        c.is_ascii() && // ASCII 以外を除外（入力行は ASCII だけを扱う）
        !c.is_control() && // 制御文字を除外
        ((*c != ' ') || !self.shift_pressed) && // Shift+Space を除外
        !self.ctrl_pressed && // Ctrl 押下中は除外
        !self.direct.is_active() // 直接演奏モードの中は除外
    }
    /// 直前の文字が prev_char なら、その2文字（直前の文字と今回の入力）を消して
    /// symbol に差し替える。差し替えたら true を返す。
    fn try_convert_to_symbol(&mut self, prev_char: char, symbol: char) -> bool {
        if self.input_locate > 0
            && self.input_text.chars().nth(self.input_locate - 1) == Some(prev_char)
        {
            self.input_text.remove(self.input_locate - 1);
            self.input_locate -= 1;
            self.input_text.insert(self.input_locate, symbol);
            self.input_locate += 1;
            self.just_after_hokan = false;
            true
        } else {
            false
        }
    }
    fn input_letter(&mut self, ltr: &char) {
        // "eq" を "=" に、"ps" を "+" に、"mn" を "-" に変換
        if (*ltr == 'q' && self.try_convert_to_symbol('e', '='))
            || (*ltr == 's' && self.try_convert_to_symbol('p', '+'))
            || (*ltr == 'n' && self.try_convert_to_symbol('m', '-'))
        {
            return;
        }
        self.input_text.insert(self.input_locate, *ltr);
        self.input_locate += 1;
        // 括弧の補完
        if *ltr == '(' {
            self.input_text.insert(self.input_locate, ')');
            self.just_after_hokan = true;
        } else if *ltr == '[' {
            self.input_text.insert(self.input_locate, ']');
            self.just_after_hokan = true;
        } else if *ltr == '{' {
            self.input_text.insert(self.input_locate, '}');
            self.just_after_hokan = true;
        } else {
            self.just_after_hokan = false;
        }
        // space を . に変換
        if self.input_text.chars().any(|x| x == ' ') {
            let itx = self.input_text.clone();
            self.input_text = itx.replacen(' ', ".", 100); // egui とぶつかり replace が使えない
        }
    }
    /// 手入力で Enter キーが押された
    fn pressed_enter(&mut self, graphmsg: &mut Vec<GraphicMsg>) {
        let itxt = self.input_text.clone();
        if itxt.is_empty() {
            return;
        }
        self.input_text = "".to_string();
        self.input_locate = 0;

        // && で区切られた複数コマンドの処理
        if itxt.contains("&&") {
            let commands: Vec<&str> = itxt.split("&&").collect();
            for cmd in commands {
                self.set_command(cmd.to_string(), graphmsg);
            }
        } else {
            self.set_command(itxt, graphmsg);
        }
    }
    pub fn set_command(&mut self, itxt: String, graphmsg: &mut Vec<GraphicMsg>) {
        let chr = itxt.chars().nth(0).unwrap_or(' ');
        if chr != '!' {
            self.one_command(itxt, graphmsg, true);
        } else {
            self.non_logged_command(itxt, graphmsg);
        }
    }

    //*******************************************************************
    //          File 関連操作
    //*******************************************************************
    /// Log に記録しないコマンドを処理 (例: !q, !load, !clear)
    fn non_logged_command(&mut self, itxt: String, graphmsg: &mut Vec<GraphicMsg>) {
        if itxt == "!q" || itxt == "!quit" {
            // The end of the App
            self.cmd.send_quit();
            self.gen_log(0, "".to_string());
            println!("That's all. Thank you!");
            std::process::exit(0);
        } else if itxt.starts_with("!s") || itxt.starts_with("!save") {
            // Save Command
            self.save_command(itxt);
        } else if itxt.starts_with("!cnv2tl") {
            // convert to timeline file
            self.convert_to_timeline_file(&itxt[0..]);
        } else {
            match self
                .load_session
                .handle_file_command(&itxt, self.cmd.get_path().as_deref())
            {
                FileCommandResult::Handled(plan) => {
                    for action in plan.actions {
                        self.apply_file_action(action, graphmsg);
                    }
                    if let Some(notice) = plan.notice {
                        self.set_answer_line(Self::file_notice_text(notice));
                    }
                }
                FileCommandResult::NotHandled => {
                    self.set_answer_line("Unknown command".to_string());
                }
            }
        }
    }
    fn file_notice_text(notice: FileNotice) -> String {
        match notice {
            FileNotice::LoadedFromFile(file_name) => format!("Loaded from file: {}.lpn", file_name),
            FileNotice::NoFile => "No File.".to_string(),
            FileNotice::LoadFailed => "Can't open a file.".to_string(),
            FileNotice::AllDataCleared => "All data cleared!".to_string(),
            FileNotice::NoSuchBlock => "No such block.".to_string(),
            FileNotice::NoData => "No Data!".to_string(),
            FileNotice::NoSuchMeasure => "No such measure.".to_string(),
            FileNotice::NoFileLoaded => "No file loaded".to_string(),
        }
    }
    /// Answer に出力する文字列をセットする
    fn set_answer_line(&mut self, answer: String) {
        if answer.contains('\n') {
            for line in answer.lines() {
                self.scroll_lines
                    .push((TextAttribute::Answer, "".to_string(), line.to_string()));
            }
        } else {
            self.scroll_lines
                .push((TextAttribute::Answer, "".to_string(), answer)); // for display answer
        }
    }
    fn save_command(&mut self, itxt: String) {
        let itxts = split_by('.', itxt);
        let fname = if itxts.len() >= 2 {
            itxts[1].clone()
        } else {
            "".to_string()
        };
        let num = extract_number_from_parentheses(&itxts[0]).unwrap_or(0);
        self.gen_log(num, fname);
        self.scroll_lines.push((
            TextAttribute::Answer,
            "".to_string(),
            "log saved!".to_string(),
        ));
    }
    fn convert_to_timeline_file(&mut self, itxt: &str) {
        println!("Convert to Timeline File");
        let itxts = split_by('.', itxt.to_string());
        if itxts.len() >= 2 {
            cnv_file::convert_to_timeline(itxts[1].clone(), self.cmd.get_path().as_deref());
            self.scroll_lines.push((
                TextAttribute::Answer,
                "".to_string(),
                "Converted to Timeline File!".to_string(),
            ));
        }
    }
    fn apply_file_action(&mut self, action: FileAction, graphmsg: &mut Vec<GraphicMsg>) {
        match action {
            FileAction::Dispatch { dispatch, playable } => {
                self.send_loaddata_to_elapse(
                    graphmsg,
                    dispatch.cmd_type,
                    playable,
                    dispatch.loaded,
                    dispatch.next_msr,
                );
            }
            FileAction::RunRawCommands(cmds) => {
                cmds.iter().for_each(|txt| {
                    self.one_command(txt.clone(), graphmsg, false);
                });
            }
            FileAction::SetInputText(txt) => {
                self.input_text = only_ascii(&txt);
            }
            FileAction::SetMeasure(msr0) => {
                self.cmd.set_measure(msr0);
            }
            FileAction::ClearEngineData => {
                self.cmd.send_clear();
            }
        }
    }
    /// Auto Load  called from main::update()
    pub fn auto_load_command(&mut self, guiev: &GuiEv, graphmsg: &mut Vec<GraphicMsg>) {
        let crnt = guiev.get_msr_tick();
        if let Some(dispatch) = self
            .load_session
            .poll_auto_load(crnt, Self::COMMAND_INPUT_REST_TICK)
        {
            self.send_loaddata_to_elapse(
                graphmsg,
                dispatch.cmd_type,
                true,
                dispatch.loaded,
                dispatch.next_msr,
            );
        }
    }
    /// ロードされたファイルの内容を Elapse Engine に送る
    fn is_fitting_command(ttype: SessionCmdType, onecmd: &str) -> bool {
        let cnd = onecmd.chars().any(|c| c == '[')
            || onecmd.chars().any(|c| c == ']')
            || onecmd.contains("L1")
            || onecmd.contains("L2")
            || onecmd.contains("R1")
            || onecmd.contains("R2");
        match ttype {
            SessionCmdType::Phrase => cnd,
            SessionCmdType::Realtime => !cnd,
            _ => true,
        }
    }
    fn send_loaddata_to_elapse(
        &mut self,
        graphmsg: &mut Vec<GraphicMsg>,
        txt_type: SessionCmdType,
        playable: bool,
        loaded: Vec<String>,
        next_msr: Option<i32>,
    ) {
        let mut answer: bool = false;
        for onecmd in loaded.iter() {
            if Self::is_fitting_command(txt_type, onecmd) {
                if playable {
                    self.one_command(onecmd.clone(), graphmsg, false);
                    answer = true;
                } else {
                    self.set_history(" >History: ".to_string(), onecmd.clone(), None);
                }
            }
        }
        if answer && next_msr.is_some() {
            self.scroll_lines.push((
                TextAttribute::Answer,
                "".to_string(),
                format!("Transferred to play measure {}", next_msr.unwrap_or(0)),
            ));
        }
    }
    //*******************************************************************
    //          General Task
    //*******************************************************************
    /// 一行分のコマンド入力（手入力＆ファイル入力）
    fn one_command(&mut self, itxt: String, graphmsg: &mut Vec<GraphicMsg>, verbose: bool) {
        // 直接演奏モードの出入り（モードは InputText が持つので、ここで受ける）
        let direct_answer = match itxt.as_str() {
            "dp" | "directplay" => {
                self.direct.enter();
                Some("Direct play mode. Press Esc to exit.")
            }
            "dp.off" | "directplay.off" => {
                if let Some(msg) = self.direct.exit() {
                    self.cmd.sndr.send_msg_to_elapse(ElpsMsg::Direct(msg));
                }
                Some("Exited direct play mode.")
            }
            _ => None,
        };
        if let Some(answer) = direct_answer {
            let answer = answer.to_string();
            let answer0 = if verbose { Some(&answer) } else { None };
            self.set_history("".to_string(), itxt, answer0);
            return;
        }
        //let time = get_crnt_date_txt();
        let msg = if let Some(answer) = self.cmd.put_and_get_responce(&itxt) {
            let answer0 = if verbose { Some(&(answer.0)) } else { None };
            self.set_history("".to_string(), itxt, answer0);
            answer.1
        } else {
            GraphicMsg::NoMsg
        };
        graphmsg.push(msg);
    }
    /// 入力したコマンドを履歴に追加
    fn set_history(&mut self, prefix: String, itxt: String, answer: Option<&String>) {
        self.history_cnt = self.history.set_scroll_text(prefix.clone(), itxt.clone()); // input history
        self.scroll_lines
            .push((TextAttribute::Common, prefix, itxt)); // for display text
        if let Some(a) = answer {
            self.set_answer_line(a.to_string());
        }
    }
}
/// 入力行は ASCII だけを扱う（カーソル位置を文字数で数え、String の位置はバイト数のため）
fn only_ascii(txt: &str) -> String {
    txt.chars().filter(|c| c.is_ascii()).collect()
}
