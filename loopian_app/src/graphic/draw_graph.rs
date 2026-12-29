//  Created by Hasebe Masahiko on 2024/11/06.
//  Copyright (c) 2024 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use bevy::text::Font;
use nannou::prelude::*;
use std::fs::File;
use std::io::Read;

use loopian_graphic_api::font::*;

use super::generative_view::*;
use super::guiev::*;
use super::view_waterripple::WaterRipple;
use crate::cmd::input_txt::InputText;
use crate::common::lpnlib::*;
use crate::common::txt_common::*;
pub type Resize = loopian_graphic_api::Resize;

//*******************************************************************
//      struct Resize
//*******************************************************************
// Resize is provided by loopian_graphic_api.
//*******************************************************************
//      struct Graphic
//*******************************************************************
/// Scroll Text の濃さ
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScrollDensity {
    Full,
    Pale,
    VeryPale,
    Hidden,
}
/// Text の表示状態。Scroll Text の濃さ4種類と、Input Window の有無の組み合わせ
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TextVisible {
    scroll: ScrollDensity,
    input: bool,
}
impl TextVisible {
    const DEFAULT: TextVisible = TextVisible {
        scroll: ScrollDensity::Full,
        input: true,
    };
    /// 同じ濃さで Input Window あり → なし と進み、その次に濃さを変える
    fn next(&self) -> TextVisible {
        if self.input {
            return TextVisible {
                scroll: self.scroll,
                input: false,
            };
        }
        let scroll = match self.scroll {
            ScrollDensity::Full => ScrollDensity::Pale,
            ScrollDensity::Pale => ScrollDensity::VeryPale,
            ScrollDensity::VeryPale => ScrollDensity::Hidden,
            ScrollDensity::Hidden => ScrollDensity::Full,
        };
        TextVisible {
            scroll,
            input: true,
        }
    }
}

#[derive(Debug, Clone)]
struct AutoGraphState {
    bar: usize,
    patterns: Vec<GraphicPatternSpec>,
    next_index: usize,
    measure_count: usize,
    last_msr: Option<i32>,
}

impl AutoGraphState {
    fn new(bar: usize, patterns: Vec<GraphicPatternSpec>) -> Self {
        Self {
            bar,
            patterns,
            next_index: 0,
            measure_count: 0,
            last_msr: None,
        }
    }

    fn next_pattern(&mut self, msr: i32) -> Option<GraphicPatternSpec> {
        if self.last_msr == Some(msr) {
            return None;
        }
        self.last_msr = Some(msr);

        if !self.measure_count.is_multiple_of(self.bar) || self.patterns.is_empty() {
            self.measure_count += 1;
            return None;
        }

        let pattern = self.patterns[self.next_index].clone();
        self.next_index = (self.next_index + 1) % self.patterns.len();
        self.measure_count += 1;
        Some(pattern)
    }
}

pub struct Graphic {
    graphmsg: Vec<GraphicMsg>,
    _fonts: Vec<Handle<Font>>, // 読み込んだフォント（保持しておく必要がある）
    rs: Resize,
    svce: Option<Box<dyn GenerativeView>>, // Generaative View
    gmode: GraphMode,                      // Graph Mode  (Light or Dark)
    text_visible: TextVisible,
    part_visible: bool, // 各パートの状況を表示するか
    crnt_time: f32,
    top_visible_line: usize,
    max_lines_in_window: usize,
    max_lines: usize,
    crnt_line: usize,
    title: String,
    subtitle: String,
    auto_graph: Option<AutoGraphState>,
}

//*******************************************************************
//      impl Graphic
//*******************************************************************
impl Graphic {
    const SCRTXT_FONT_HEIGHT: f32 = 25.0;
    const SCRTXT_FONT_WIDTH: f32 = 12.0;
    const SCRTXT_BOTTOM_MARGIN: f32 = 160.0;
    const TOP_MARGIN: f32 = 40.0;
    const TOP_MARGIN_WITH_TITLE: f32 = 160.0;
    // color
    const CURSOR_GRAY: u8 = 200;
    const ALMOST_WHITE: u8 = 230;
    const ALMOST_BLACK: u8 = 60;
    const WHITE_BACK: u8 = 16;
    const BLACK_BACK: u8 = 240;

    pub fn new(app: &App) -> Graphic {
        // フォントをロード（初期化時に一度だけ）
        let fonts = FONT_FILES.iter().map(|f| Self::load_font(app, f)).collect();

        Self {
            graphmsg: Vec::new(),
            _fonts: fonts,
            rs: Resize::default(),
            svce: Some(Box::new(WaterRipple::new(GraphMode::Dark))),
            gmode: GraphMode::Dark,
            text_visible: TextVisible::DEFAULT,
            part_visible: true,
            crnt_time: 0.0,
            top_visible_line: 0,
            max_lines_in_window: 0,
            max_lines: 0,
            crnt_line: 0,
            title: String::new(),
            subtitle: String::new(),
            auto_graph: None,
        }
    }
    /// フォントを読み込んで登録する。以後、ファミリー名で指定できる
    fn load_font(app: &App, font_path: &str) -> Handle<Font> {
        let assets = Self::assets_path().expect("The asset path cannot be found.");
        let font_path = assets.join("fonts").join(font_path); // フォントファイルのパスを指定

        // フォントファイルをバイト列として読み込む
        let mut file = File::open(&font_path).expect("Failed to open font file");
        let mut font_data = Vec::new();
        file.read_to_end(&mut font_data)
            .expect("Failed to load font file");

        // バイト列からフォントを作成して登録
        app.asset_server().add(Font::from_bytes(font_data))
    }
    /// 実行ファイルの場所から assets フォルダを探す（nannou 0.19 の assets_path() と同じ探し方）
    fn assets_path() -> Result<std::path::PathBuf, nannou::find_folder::Error> {
        let exe_path = std::env::current_exe()?;
        let exe_dir = exe_path
            .parent()
            .ok_or(nannou::find_folder::Error::NotFound)?;
        nannou::find_folder::Search::ParentsThenKids(5, 3)
            .of(exe_dir.into())
            .for_folder("assets")
    }
    pub fn graph_msg(&mut self) -> &mut Vec<GraphicMsg> {
        &mut self.graphmsg
    }
    pub fn set_rs(&mut self, rs: Resize) {
        self.rs = rs;
    }
    pub fn bgcolor(&self) -> Srgba {
        match self.gmode {
            GraphMode::Dark => Srgba::rgb_u8(Self::WHITE_BACK, Self::WHITE_BACK, Self::WHITE_BACK),
            GraphMode::Light => Srgba::rgb_u8(Self::BLACK_BACK, Self::BLACK_BACK, Self::BLACK_BACK),
        }
    }

    //*******************************************************************
    //      Operate Events & Update Model
    //          crnt_time: [sec]
    //*******************************************************************
    pub fn update_lpn_model(&mut self, guiev: &mut GuiEv, itxt: &InputText, crnt_time: f32) {
        self.crnt_time = crnt_time;

        // 画面モードの変化イベントの受信
        if !self.graphmsg.is_empty() {
            // `msg` is owned; pass by reference to the handler.
            let msg = self.graphmsg.remove(0);
            self.rcv_graph_command(guiev, crnt_time, &msg);
        }

        // Note/Beat Event を受信、generative_view へ送る
        if let Some(gev) = guiev.get_graphic_ev() {
            for ev in gev {
                match ev {
                    GraphicEv::NoteEv(nev) => {
                        let nt: i32 = nev.key_num as i32;
                        let vel: i32 = nev.vel as i32;
                        let pt: i32 = nev.pt as i32;
                        if let Some(sv) = self.svce.as_mut() {
                            sv.note_on(nt, vel, pt, crnt_time);
                        }
                    }
                    GraphicEv::BeatEv(beat) => {
                        if beat == 0 {
                            self.apply_auto_graphic(guiev, crnt_time);
                        }
                        let bpm = guiev
                            .get_indicator(INDC_BPM)
                            .parse::<f32>()
                            .unwrap_or(100.0)
                            .clamp(20.0, 300.0); // 20 - 300 bpm の範囲
                        let draw_time = 60.0 / bpm; // 一拍あたりの描画時間
                        if let Some(sv) = self.svce.as_mut() {
                            sv.on_beat(beat, crnt_time, draw_time);
                        }
                    }
                }
            }
            guiev.clear_graphic_ev();
        }

        // generative_view の更新
        if let Some(sv) = self.svce.as_mut() {
            sv.update_model(crnt_time, self.rs.clone());
        }

        // Scroll Text の更新
        self.update_scroll_text(itxt);
    }
    /// Graphic Command の受信
    fn rcv_graph_command(&mut self, guiev: &mut GuiEv, crnt_time: f32, msg: &GraphicMsg) {
        match msg {
            GraphicMsg::LightMode => {
                self.gmode = GraphMode::Light;
                if let Some(sv) = self.svce.as_mut() {
                    sv.set_mode(GraphMode::Light);
                }
            }
            GraphicMsg::DarkMode => {
                self.gmode = GraphMode::Dark;
                if let Some(sv) = self.svce.as_mut() {
                    sv.set_mode(GraphMode::Dark);
                }
            }
            GraphicMsg::TextVisibleCtrl => {
                self.text_visible = self.text_visible.next();
            }
            GraphicMsg::PartVisible(visible) => {
                self.part_visible = *visible;
            }
            GraphicMsg::Title(title, subtitle) => {
                self.title = title.clone();
                self.subtitle = subtitle.clone();
            }
            GraphicMsg::AutoPattern { bar, patterns } => {
                if patterns.is_empty() {
                    self.auto_graph = None;
                } else {
                    self.auto_graph = Some(AutoGraphState::new(*bar, patterns.clone()));
                }
            }
            GraphicMsg::AutoOff => {
                self.auto_graph = None;
            }
            _ => {
                // graphic pattern の変更
                self.apply_graphic_msg(guiev, crnt_time, msg);
            }
        }
    }
    fn apply_graphic_msg(&mut self, guiev: &mut GuiEv, crnt_time: f32, msg: &GraphicMsg) {
        if let Some(svce) = get_view_instance(guiev, crnt_time, msg, self.gmode, FONT_NRM) {
            self.svce = Some(svce);
        }
    }
    fn apply_auto_graphic(&mut self, guiev: &mut GuiEv, crnt_time: f32) {
        let msr = guiev.get_msr_tick().msr;
        let Some(auto_graph) = self.auto_graph.as_mut() else {
            return;
        };
        let Some(pattern) = auto_graph.next_pattern(msr) else {
            return;
        };

        let msg = GraphicMsg::Pattern {
            name: pattern.name,
            arg: pattern.arg,
        };
        self.apply_graphic_msg(guiev, crnt_time, &msg);
    }
    fn update_scroll_text(&mut self, itxt: &InputText) {
        // generating max_lines_in_window, and updating self.top_visible_line
        let scroll_texts = itxt.get_scroll_lines();
        let total_lines = scroll_texts.len();
        let mut top_visible_line = self.top_visible_line;
        let sz_y_limit = if self.title.is_empty() && self.subtitle.is_empty() {
            Graphic::SCRTXT_BOTTOM_MARGIN + Graphic::TOP_MARGIN
        } else {
            Graphic::SCRTXT_BOTTOM_MARGIN + Graphic::TOP_MARGIN_WITH_TITLE
        };
        let max_lines_in_window =
            ((self.rs.full_size_y - sz_y_limit) as usize) / (Graphic::SCRTXT_FONT_HEIGHT as usize);
        let max_lines = if total_lines < max_lines_in_window {
            // not filled yet
            total_lines
        } else {
            max_lines_in_window
        };
        let max_histories = scroll_texts
            .iter()
            .filter(|x| x.0 == TextAttribute::Common)
            .collect::<Vec<_>>()
            .len();

        // Adjust top_visible_line
        let crnt_history = itxt.get_history_locate();
        let mut crnt_line: usize = total_lines;
        if crnt_history < max_histories {
            // 対応する履歴が全体のどの位置にあるかを調べる
            let mut linecnt = 0;
            for (i, st) in scroll_texts.iter().enumerate().take(total_lines) {
                if st.0 == TextAttribute::Common {
                    if linecnt == crnt_history {
                        crnt_line = i;
                        break;
                    }
                    linecnt += 1;
                }
            }
            top_visible_line = if crnt_line < top_visible_line {
                crnt_line
            } else if crnt_line >= top_visible_line + max_lines_in_window {
                crnt_line - max_lines_in_window + 1
            } else {
                top_visible_line
            };
        } else if total_lines >= max_lines_in_window {
            top_visible_line = total_lines - max_lines_in_window;
        }

        self.top_visible_line = top_visible_line;
        self.max_lines_in_window = max_lines_in_window;
        self.max_lines = max_lines;
        self.crnt_line = crnt_line;
    }

    //*******************************************************************
    //      View (no mutable self)
    //*******************************************************************
    pub fn view_loopian(&self, draw: Draw, guiev: &GuiEv, itxt: &InputText, tm: f32) {
        // Scroll Text の表示
        let scroll = self.text_visible.scroll;
        if matches!(scroll, ScrollDensity::Pale | ScrollDensity::VeryPale) {
            self.scroll_text(draw.clone(), itxt, scroll);
        }
        // Title の表示
        self.view_title(draw.clone());

        // Gererative Pattern
        self.view_loopian_generative_view(draw.clone(), tm);

        // Input Text 表示
        if scroll == ScrollDensity::Full {
            self.scroll_text(draw.clone(), itxt, scroll);
        }
        if self.text_visible.input {
            self.input_text(draw.clone(), itxt, tm);
        }

        // Eight Indicator の表示
        self.eight_indicator(draw.clone(), guiev);
    }
    fn view_loopian_generative_view(&self, draw: Draw, tm: f32) {
        if let Some(sv) = self.svce.as_ref() {
            sv.disp(draw.clone(), tm, self.rs.clone());
        }
    }
    /// title の描画
    fn view_title(&self, draw: Draw) {
        const TOP_MARGIN: f32 = 40.0;
        const SUB_TOP_MARGIN: f32 = 90.0;
        let title_color = self.get_text_color(false);
        if !self.subtitle.is_empty() {
            draw.text(self.subtitle.as_str())
                .font(FONT_TITLE) // 事前にロードしたフォントを使用
                .font_size(20)
                .color(title_color)
                .center_justify()
                .x_y(0.0, self.rs.full_size_y / 2.0 - SUB_TOP_MARGIN)
                .w_h(self.rs.full_size_x - 80.0, 80.0);
        }
        if !self.title.is_empty() {
            draw.text(self.title.as_str())
                .font(FONT_TITLE) // 事前にロードしたフォントを使用
                .font_size(36)
                .color(title_color)
                .center_justify()
                .x_y(0.0, self.rs.full_size_y / 2.0 - TOP_MARGIN)
                .w_h(self.rs.full_size_x - 80.0, 80.0);
        }
        draw.text(&get_crnt_date_txt())
            .font(FONT_NRM)
            .font_size(14)
            .color(title_color)
            .center_justify()
            .x_y(0.0, 16.0 - self.rs.full_size_y / 2.0)
            .w_h(200.0, 200.0); // nannou 0.19 の既定サイズ
        draw.text("Loopian")
            .font(FONT_SERIF) // 事前にロードしたフォントを使用
            .font_size(28)
            .color(title_color)
            .center_justify()
            .x_y(-65.0, 52.0 - self.rs.full_size_y / 2.0)
            .w_h(self.rs.full_size_x - 200.0, 40.0);
        draw.text("by Kigakudoh")
            .font(FONT_SERIF) // 事前にロードしたフォントを使用
            .font_size(18)
            .color(title_color)
            .center_justify()
            .x_y(50.0, 50.0 - self.rs.full_size_y / 2.0)
            .w_h(200.0, 200.0); // nannou 0.19 の既定サイズ
        draw.text(&format!("Ver.{}", crate::VERSION))
            .font(FONT_SERIF) // 事前にロードしたフォントを使用
            .font_size(18)
            .color(Srgba::rgb_u8(130, 130, 130))
            .center_justify()
            .x_y(
                self.rs.full_size_x / 2.0 - 50.0,
                24.0 - self.rs.full_size_y / 2.0,
            )
            .w_h(200.0, 200.0); // nannou 0.19 の既定サイズ
    }
    /// Eight Indicator の描画
    fn eight_indicator(&self, draw: Draw, guiev: &GuiEv) {
        let txt_color = self.get_text_color(false);
        let msr = guiev.get_indicator(INDC_TICK);
        let top_margin = if self.title.is_empty() && self.subtitle.is_empty() {
            Graphic::TOP_MARGIN
        } else {
            Graphic::TOP_MARGIN_WITH_TITLE
        };
        let eight_indic_top = self.rs.full_size_y / 2.0 - top_margin;
        draw.text(msr)
            .font(FONT_BOLD)
            .font_size(40)
            .color(txt_color)
            .left_justify()
            .x_y(self.rs.eight_indic_left - 25.0, eight_indic_top)
            .w_h(400.0, 40.0);

        let bpm = guiev.get_indicator(INDC_BPM);
        let txt_mcolor = self.get_text_color(true);
        draw.text("bpm:")
            .font(FONT_BOLD)
            .font_size(28)
            .color(txt_mcolor)
            .left_justify()
            .x_y(self.rs.eight_indic_left, eight_indic_top - 70.0)
            .w_h(400.0, 40.0);
        draw.text(bpm)
            .font(FONT_BOLD)
            .font_size(28)
            .color(txt_color)
            .left_justify()
            .x_y(self.rs.eight_indic_left + 120.0, eight_indic_top - 70.0)
            .w_h(400.0, 40.0);

        let meter = guiev.get_indicator(INDC_METER);
        draw.text("meter:")
            .font(FONT_BOLD)
            .font_size(28)
            .color(txt_mcolor)
            .left_justify()
            .x_y(self.rs.eight_indic_left, eight_indic_top - 110.0)
            .w_h(400.0, 40.0);
        draw.text(meter)
            .font(FONT_BOLD)
            .font_size(28)
            .color(txt_color)
            .left_justify()
            .x_y(self.rs.eight_indic_left + 120.0, eight_indic_top - 110.0)
            .w_h(400.0, 40.0);

        let key = guiev.get_indicator(INDC_KEY);
        draw.text("key:")
            .font(FONT_BOLD)
            .font_size(28)
            .color(txt_mcolor)
            .left_justify()
            .x_y(self.rs.eight_indic_left, eight_indic_top - 150.0)
            .w_h(400.0, 40.0);
        draw.text(key)
            .font(FONT_BOLD)
            .font_size(28)
            .color(txt_color)
            .left_justify()
            .x_y(self.rs.eight_indic_left + 120.0, eight_indic_top - 150.0)
            .w_h(400.0, 40.0);

        if !self.part_visible {
            return;
        }
        let mut available_part = 0.0;
        for i in 0..(MAX_KBD_PART + MAX_VIOLIN_PART) {
            if let Some(pt_sts) = guiev.get_indicator_direct(INDC_PART + i) {
                let part_num = return_part_num(i);
                draw.text(&(get_part_txt(part_num).to_string() + "  " + pt_sts))
                    .font(FONT_BOLD)
                    .font_size(20)
                    .color(txt_color)
                    .left_justify()
                    .x_y(
                        self.rs.eight_indic_left,
                        eight_indic_top - 190.0 - available_part * 30.0,
                    )
                    .w_h(400.0, 30.0);
                available_part += 1.0;
            }
        }
    }
    /// Input Text の描画
    fn input_text(&self, draw: Draw, itxt: &InputText, tm: f32) {
        const INPUT_TXT_Y_SZ: f32 = 40.0;
        const LETTER_SZ_X: f32 = 15.0;
        const CURSOR_THICKNESS: f32 = 5.0;
        const CURSOR_HEIGHT_ADJ: f32 = 18.0;
        const LETTER_MARGIN_Y: f32 = 3.0;
        const PROMPT_LTR_NUM: f32 = 3.0; // プロンプト文字数分のスペース

        let input_txt_w_sz = self.rs.get_full_size_x() - 100.0;
        let input_bg_color: Srgba = Srgba::rgb_u8(50, 50, 50);
        let input_locate_x: f32 = self.rs.input_txt_left; // 入力スペースの中心座標
        let input_locate_y: f32 = self.rs.input_txt_top; // 入力スペースの中心座標
        let left_edge: f32 = input_locate_x - input_txt_w_sz / 2.0;
        let input_start_x: f32 = left_edge + 10.0;

        let (input_lines, cursor_locate, cursor_line) =
            itxt.get_input_text(input_txt_w_sz - PROMPT_LTR_NUM * LETTER_SZ_X, LETTER_SZ_X);
        let lines = if input_lines.is_empty() {
            1
        } else {
            input_lines.len()
        };

        // 行数に応じて入力ボックスの中心と高さを決める（下端を固定して上方向へ伸ばす）
        let line_h = INPUT_TXT_Y_SZ;
        let box_h = (lines as f32) * line_h;
        // ボックスの中心位置（下端を固定したまま高さを伸ばすための中心計算）
        let box_center_y = input_locate_y + ((lines as f32 - 1.0) * line_h) / 2.0;

        // Input Space（高さは行数に応じる）
        draw.rect()
            .color(input_bg_color)
            .x_y(input_locate_x, box_center_y)
            .w_h(input_txt_w_sz, box_h)
            .stroke_weight(0.2)
            .stroke_color(WHITE);

        // 下端基準のテキスト描画用 Y 基準（bottom baseline）
        let bottom_y = box_center_y - box_h / 2.0 + 20.0;
        // プロンプト／カーソルのベース Y（最下行）
        let base_y = bottom_y + line_h / 2.0 + LETTER_MARGIN_Y - line_h / 2.0;

        // プロンプトの描画（最上行に揃える）
        // 直接演奏モードの中は `R1-` のように表示する
        let prompt_mark = if itxt.is_direct_mode() { "-" } else { ">" };
        let prompt_txt: &str = &(get_part_txt(itxt.get_input_part()).to_string() + prompt_mark);
        let txt_color = self.get_text_color(true);
        for (i, c) in prompt_txt.chars().enumerate() {
            draw.text(&c.to_string())
                .font(FONT_BOLD) // 事前にロードしたフォントを使用
                .font_size(24)
                .color(txt_color)
                .left_justify()
                .x_y(
                    (i as f32) * LETTER_SZ_X + input_start_x,
                    base_y + (lines as f32 - 1.0) * line_h,
                )
                .w_h(LETTER_SZ_X, line_h);
        }

        // Cursor（最下行に揃える）
        let cursor_y = base_y - CURSOR_HEIGHT_ADJ;
        if (tm % 0.5) < 0.3 {
            // Cursor Blink
            draw.rect()
                .color(LIGHT_GRAY)
                .x_y(
                    (cursor_locate + PROMPT_LTR_NUM) * LETTER_SZ_X + input_start_x,
                    cursor_y + ((lines - cursor_line - 1) as f32) * line_h,
                )
                .w_h(LETTER_SZ_X, CURSOR_THICKNESS);
        }

        // テキストを描画（最下行を基準に上方向へ積む）
        let txt_color = Srgba::rgb_u8(Self::ALMOST_WHITE, Self::ALMOST_WHITE, Self::ALMOST_WHITE);
        for (l, displayed_txt) in input_lines.iter().enumerate() {
            let displayed_txt = displayed_txt.as_str();
            // 下からのオフセット（最下行が offset = 0）
            let offset_from_bottom = (lines - 1).saturating_sub(l) as f32;
            let y = base_y + offset_from_bottom * line_h;
            for (i, c) in displayed_txt.chars().enumerate() {
                draw.text(&c.to_string())
                    .font(FONT_BOLD) // 事前にロードしたフォントを使用
                    .font_size(24)
                    .color(txt_color)
                    .left_justify()
                    .x_y(
                        ((i as f32) + PROMPT_LTR_NUM) * LETTER_SZ_X + input_start_x,
                        y,
                    )
                    .w_h(LETTER_SZ_X, line_h);
            }
        }
        // 座標チェック用デバッグ表示
        //draw.rect().color(srgb8(255,0,0)).x_y(left_edge, base_y).w_h(4.0,4.0);
        //draw.rect().color(srgb8(0,255,0)).x_y(input_start_x, base_y).w_h(4.0,4.0);
    }
    /// Scroll Text の描画
    fn scroll_text(&self, draw: Draw, itxt: &InputText, density: ScrollDensity) {
        fn get_ratio(cnt: usize, max_lines_in_window: usize, gmode: GraphMode) -> f32 {
            let position = (max_lines_in_window - cnt) as f32;
            let fbase = max_lines_in_window as f32;
            if fbase == 0.0 {
                1.0
            } else {
                // 薄くなる比率を計算
                if gmode == GraphMode::Light {
                    (fbase * 4.5) / (fbase + (position * 3.5))
                } else {
                    (fbase + (position * 2.0)) / (fbase * 3.0)
                }
            }
        }
        const LINE_THICKNESS: f32 = 2.0;
        const SCRTXT_FONT_SIZE: u32 = 18;
        const UNDERLINE_POS_ADJ_X: f32 = -100.0;
        const UNDERLINE_POS_ADJ_Y: f32 = 14.0;

        // Draw Letters
        let scroll_txt_bottom = -self.rs.full_size_y / 2.0 + Graphic::SCRTXT_BOTTOM_MARGIN;
        let top_visible_line = self.top_visible_line;
        let max_lines = self.max_lines;
        let crnt_line = self.crnt_line;
        let scroll_texts = itxt.get_scroll_lines();

        for i in 0..max_lines {
            if top_visible_line + i >= scroll_texts.len() {
                break;
            }
            let past_text_set = scroll_texts[top_visible_line + i].clone();
            let answer = past_text_set.0 == TextAttribute::Answer;
            let past_text = format!("{}{}", past_text_set.1, past_text_set.2);
            let ltrcnt = past_text.chars().count();
            let center_adjust = ltrcnt as f32 * Graphic::SCRTXT_FONT_WIDTH / 2.0;
            let dissapiering = get_ratio(max_lines - 1 - i, self.max_lines_in_window, self.gmode);
            let alpha = match density {
                ScrollDensity::Full => 1,
                ScrollDensity::Pale => 2,
                ScrollDensity::VeryPale => 3,
                ScrollDensity::Hidden => return,
            };

            // underline
            if top_visible_line + i == crnt_line {
                draw.rect()
                    .color(Srgba::rgb_u8(
                        (Self::CURSOR_GRAY as f32 * dissapiering) as u8 / alpha,
                        (Self::CURSOR_GRAY as f32 * dissapiering) as u8 / alpha,
                        (Self::CURSOR_GRAY as f32 * dissapiering) as u8 / alpha,
                    ))
                    .x_y(
                        self.rs.scroll_txt_left + center_adjust + UNDERLINE_POS_ADJ_X,
                        scroll_txt_bottom
                            + Graphic::SCRTXT_FONT_HEIGHT * ((max_lines - 1 - i) as f32)
                            - UNDERLINE_POS_ADJ_Y,
                    )
                    .w_h(Graphic::SCRTXT_FONT_WIDTH * (ltrcnt as f32), LINE_THICKNESS);
            }

            // string
            let tcolor = self.get_text_color(answer);
            let [r, g, b, _] = tcolor.to_u8_array();
            let txt_color = Srgba::rgb_u8(
                (r as f32 * dissapiering) as u8 / alpha,
                (g as f32 * dissapiering) as u8 / alpha,
                (b as f32 * dissapiering) as u8 / alpha,
            );
            let fontname = if answer { FONT_ITALIC } else { FONT_NRM };
            for (j, d) in past_text.chars().enumerate() {
                draw.text(&d.to_string())
                    .font(fontname)
                    .font_size(SCRTXT_FONT_SIZE)
                    .color(txt_color)
                    .left_justify()
                    .x_y(
                        self.rs.scroll_txt_left + Graphic::SCRTXT_FONT_WIDTH * (j as f32),
                        scroll_txt_bottom
                            + Graphic::SCRTXT_FONT_HEIGHT * ((max_lines - 1 - i) as f32),
                    )
                    .w_h(200.0, 200.0); // nannou 0.19 の既定サイズ
            }
        }
    }
    fn get_text_color(&self, magenta: bool) -> Srgba {
        if magenta {
            if self.gmode == GraphMode::Dark {
                //Srgba::rgb_u8(Self::ALMOST_WHITE, 0, Self::ALMOST_WHITE)
                Srgba::rgb_u8(255, 102, 204)
            } else {
                Srgba::rgb_u8(192, 71, 153)
            }
        } else if self.gmode == GraphMode::Light {
            Srgba::rgb_u8(Self::ALMOST_BLACK, Self::ALMOST_BLACK, Self::ALMOST_BLACK)
        } else {
            Srgba::rgb_u8(Self::ALMOST_WHITE, Self::ALMOST_WHITE, Self::ALMOST_WHITE)
        }
    }
}
