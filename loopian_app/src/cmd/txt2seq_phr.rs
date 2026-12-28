//  Created by Hasebe Masahiko on 2023/02/15.
//  Copyright (c) 2023 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use super::txt2seq_dp;
use crate::common::lpnlib::*;
use crate::common::txt_common::*;

//*******************************************************************
//          complement_phrase
//*******************************************************************
pub fn complement_phrase(input_text: Vec<String>, cluster_word: &str) -> Box<PhraseComplemented> {
    let mut pc = Box::new(PhraseComplemented::new());

    // 1. 分割済みメッセージから [] 内と関数チェーンを抽出
    pc.set_note_and_exp_from_msg(&input_text);

    // 2. 音符情報はさらに : で分割、auftaktの展開
    let ntdiv = split_by(':', pc.note_str.clone());
    pc.divide_atrb(ntdiv.clone());

    // 3. <> の検出と、囲まれた要素へのコマンド追加と cluster の展開
    pc.divide_arrow_bracket();
    pc.note_str = pc.note_str.replace('c', cluster_word);

    // 4. ,| 重複による休符指示の補填、()内の ',' を '@' に変換。音符のVector化
    pc.fill_omitted_note_data();
    pc.note_info = split_by(',', pc.note_str.clone());

    // 5. 音符変調関数の展開
    pc.note_repeat();
    let mut note_mod = pc.note_mod.clone();
    for (i, ne) in note_mod.iter_mut().enumerate() {
        if ne.len() >= 3 && &ne[0..3] == "rpt" {
            pc.repeat_ntimes(ne);
            note_mod.remove(i);
            break;
        }
        //if (ne.len() >= 4 && &ne[0..4] == "copy") || (ne.len() >= 2 && &ne[0..2] == "cp") {
        //    pc.copy_notes(ne);
        //}
        //if (ne.len() >= 4 && &ne[0..4] == "move") || (ne.len() >= 2 && &ne[0..2] == "mv") {
        //    pc.move_notes(ne);
        //}
    }
    pc.note_mod = note_mod; // 残りの関数は後回し

    // 6. 装飾音符を分離する
    pc.divide_acciaccatura();

    pc
}
//*******************************************************************
#[derive(Debug, Clone)]
pub struct PhraseComplemented {
    pub note_str: String,                 // []内
    pub exp_str: String,                  // []の後ろ
    pub note_attribute: Vec<Option<i16>>, // Auftakt などの属性
    pub note_info: Vec<String>,
    pub note_mod: Vec<String>,           // Note Modulation Function
    pub music_exp: Vec<String>,          // Music Expression Function
    pub accia_info: Vec<Option<String>>, // 装飾音符の情報
}

impl PhraseComplemented {
    pub fn new() -> Self {
        PhraseComplemented {
            note_str: String::new(),
            exp_str: String::new(),
            note_attribute: vec![None],
            note_info: Vec::new(),
            note_mod: Vec::new(),
            music_exp: Vec::new(),
            accia_info: Vec::new(),
        }
    }
    fn set_note_and_exp_from_msg(&mut self, msg_vec: &[String]) {
        if msg_vec.is_empty() {
            self.divide_notemod_and_musicex(Vec::new());
            return;
        }

        let top = &msg_vec[0];
        if let Some(n2) = top.find(']') {
            if top.starts_with('[') {
                self.note_str = top[1..n2].to_string();
            }
            let remain = &top[(n2 + 1)..];
            if !remain.is_empty() {
                self.exp_str = remain.to_string();
            }
        }

        let mut exp_vec: Vec<String> = if msg_vec.len() >= 2 {
            msg_vec[1..].to_vec()
        } else {
            Vec::new()
        };
        if !self.exp_str.is_empty() {
            exp_vec.insert(0, self.exp_str.clone());
        }
        exp_vec.retain(|nt| !nt.is_empty());
        self.exp_str.clear();
        self.divide_notemod_and_musicex(exp_vec);
    }
    fn divide_atrb(&mut self, mut ntdiv: Vec<String>) {
        let dnum = ntdiv.len();
        let mut nt = "".to_string();
        let mut ntatrb = vec!["".to_string()];
        let mut atrb: Vec<Option<i16>> = vec![None];
        if dnum >= 2 {
            nt = ntdiv.pop().unwrap_or("".to_string());
            ntatrb = ntdiv;
        } else if dnum == 1 {
            nt = ntdiv[0].clone();
        }

        // Attribute の調査
        for a in ntatrb.iter() {
            if a.contains('A') {
                let beat = a.chars().nth(1).unwrap_or('0').to_digit(10).unwrap_or(0);
                #[cfg(feature = "verbose")]
                println!("Auftakt Start Beat: {beat}");
                // A0, A1 は小節の頭から始まるので弱起ではない。属性を付けずに送る
                if beat > 1 {
                    atrb[0] = Some(beat as i16);
                    let mut rest = String::from("qx");
                    for _ in 0..beat - 2 {
                        rest.push('.')
                    }
                    nt = rest + "," + &nt;
                }
            }
        }

        self.note_str = nt;
        self.note_attribute = atrb;
    }
    /// 弱起の開始が 1 小節の中にあるか（弱起がなければ true）
    /// 弱起の前の休符は 4 分音符なので、拍子の分母によらず (拍 − 1) × 480 で比べる
    pub fn auftakt_fits(&self, tick_for_onemsr: i32) -> bool {
        match self.note_attribute[0] {
            Some(beat) => (beat as i32 - 1) * DEFAULT_TICK_FOR_QUARTER < tick_for_onemsr,
            None => true,
        }
    }
    /// nobar() が付いているか。繰り返さないフレーズ（`//`）には効かない
    pub fn nobar(&self) -> bool {
        self.music_exp.iter().any(|exp| exp == "nobar()")
    }
    /// Note Modulation Function と Music Expression Function を分離する
    fn divide_notemod_and_musicex(&mut self, nev: Vec<String>) {
        let mut nm: Vec<String> = Vec::new();
        let mut ne: Vec<String> = Vec::new();

        for nx in nev.iter() {
            if (nx.len() >= 3 && &nx[0..3] == "rpt")
                || (nx.len() >= 4 && &nx[0..4] == "move")
                || (nx.len() >= 2 && &nx[0..2] == "mv")
                || (nx.len() >= 4 && &nx[0..4] == "copy")
                || (nx.len() >= 2 && &nx[0..2] == "cp")
            {
                nm.push(nx.to_string());
            } else {
                ne.push(nx.to_string());
            }
        }
        if ne.is_empty() {
            ne.push("raw".to_string());
        }
        //(nm, ne)
        self.note_mod = nm;
        self.music_exp = ne;
    }
    fn divide_arrow_bracket(&mut self) {
        let nt = self.note_str.clone();
        let mut ret_str: String = "".to_string();
        let mut i = 0;
        while let Some(ltr) = nt.chars().nth(i) {
            if ltr == '<' {
                // 閉じる矢印を探し、その後ろの文字を取得
                if let Some(loc) = nt[i + 1..].chars().position(|c| c == '>') {
                    let end_arrow = i + 1 + loc;
                    let mut omit = false;
                    let mut mark = nt.chars().nth(end_arrow + 1).unwrap_or('~');
                    let mut comma = ',';
                    if mark == ',' || mark == '/' || mark == '|' {
                        comma = mark;
                        mark = '~';
                        omit = true;
                    }
                    if mark == 'p' || mark == '!' || mark == '~' || mark == 'n' {
                        for j in i + 1..end_arrow {
                            let nx = nt.chars().nth(j).unwrap_or(' ');
                            if nx == ',' || nx == '|' || nx == '/' {
                                ret_str.push(mark);
                            }
                            if let Some(c) = nt.chars().nth(j) {
                                ret_str.push(c);
                            }
                        }
                        ret_str.push(mark);
                        ret_str.push(comma);
                        if omit {
                            // markがない場合、XX で ',' の分を飛ばす
                            i = end_arrow + 1;
                        } else {
                            // mark + ',' の２文字進める(最後の XX を考慮)
                            i = end_arrow + 2;
                        }
                    }
                }
            } else {
                ret_str.push(ltr);
            }
            i += 1; // XX
        }
        self.note_str = ret_str;
    }
    /// ,| 重複による休符指示の補填、()内の ',' を '@' に変換
    fn fill_omitted_note_data(&mut self) {
        let mut dt = self.note_str.clone();
        let phr_len = dt.len();
        if phr_len == 0 {
            self.note_str = "".to_string();
            return;
        } else if phr_len >= 2 && dt.ends_with("//") {
            dt.pop();
            dt.pop();
            dt += ",LPEND";
        }

        let mut fill: String = "".to_string();
        let mut doremi = "x".to_string();
        let mut doremi_end_flag = true;
        let mut in_parentheses = false;
        for ltr in dt.chars() {
            if ltr == ',' {
                if in_parentheses {
                    doremi.push('@'); // ()内の','を、@ に変換
                } else {
                    fill += &doremi;
                    fill += ",";
                    doremi = "x".to_string(); // ,| 連続入力による、休符指示の補填
                    doremi_end_flag = true;
                }
            } else if ltr == '|' || ltr == '/' {
                fill += &doremi;
                fill += ",|,";
                doremi = "x".to_string(); // ,| 連続入力による、休符指示の補填
                doremi_end_flag = true;
            } else if doremi_end_flag {
                doremi = (ltr).to_string();
                doremi_end_flag = false;
            } else {
                doremi.push(ltr);
            }
            if ltr == '(' {
                in_parentheses = true;
            } else if ltr == ')' {
                in_parentheses = false;
            }
        }
        if !doremi.is_empty() {
            fill += &doremi;
        }
        self.note_str = fill;
        //println!("+++ Note String:  {}", self.note_str);
    }
    /// *n の繰り返しを展開する(acciaccatura も同様に展開)
    fn note_repeat(&mut self) {
        // 単一パスで '*n' を展開する実装
        let mut out: Vec<String> = Vec::with_capacity(self.note_info.len());
        for note in self.note_info.iter() {
            if let Some(pos) = note.find('*') {
                // '*' の前までを基底ノート文字列とする
                let base = note[..pos].to_string();
                let number: i32 = note[pos + 1..].parse().unwrap_or(0);
                // 最低1回は出力（既存の1つ分）。number>1 の場合は追加分を出す
                out.push(base.clone());
                if number > 1 {
                    // +- 指示がある場合は、2回目以降先頭の1文字を削除しておく（UTF-8 安全）
                    let base = if base.starts_with('-') || base.starts_with('+') {
                        base.chars().skip(1).collect::<String>()
                    } else {
                        base
                    };
                    for _ in 0..number - 1 {
                        out.push(base.clone());
                    }
                }
            } else {
                out.push(note.clone());
            }
        }
        self.note_info = out;
    }
    /// 同じ Phrase を指定回数回、コピーし追加する(acciaccatura も同様に展開)
    fn repeat_ntimes(&mut self, ne: &str) {
        let mut note_vec: Vec<String> = Vec::new();
        let num;
        if let Some(n) = extract_number_from_parentheses(ne) {
            num = n;
        } else {
            num = 1;
        }
        note_vec.extend(self.note_info.clone()); //  repeat前
        for _ in 0..num {
            note_vec.push("$RPT".to_string());
            note_vec.extend(self.note_info.clone()); // 繰り返しの中身
        }
        self.note_info = note_vec;
    }
    /// 装飾音符 (acciaccatura: アッチャッカトゥーラ) を分離する
    fn divide_acciaccatura(&mut self) {
        for nt in self.note_info.iter_mut() {
            let mut at: Option<String> = None; // 装飾音符なし
            if nt.starts_with('(') {
                // 装飾音符あり
                let mut temp = nt.clone();
                if let Some(end) = temp.find(')') {
                    at = Some(temp.drain(0..=end).collect());
                }
            }
            let acc_start = at.as_ref().map(|s| s.len()).unwrap_or(0);
            self.accia_info.push(at);
            *nt = nt[acc_start..].to_string(); // 装飾音符を削除
        }
        //println!("+++ Acciaccatura String:  {:?}", self.accia_info);
    }
    fn get_origin(&self, idx: usize) -> (Option<String>, Option<String>) {
        if idx < self.note_info.len() {
            let nt = self.note_info[idx].clone();
            let at = if idx < self.accia_info.len() {
                self.accia_info[idx].clone()
            } else {
                None
            };
            (Some(nt), at)
        } else {
            (None, None)
        }
    }
}

//*******************************************************************
///          recombine_to_internal_format
//*******************************************************************
/// recombine_to_internal_format の結果
pub struct RecombinedPhr {
    pub whole_tick: i32,
    pub do_loop: bool,
    pub nobar: bool,
    /// 小節からはみ出して、切った音・捨てた音があったか（nobar() のときは常に false）
    pub overflow: bool,
    /// 小節冒頭のタイの音価に、書けない `.` が付いていたか（`_h.`）
    pub tie_dot: bool,
    /// フレーズ先頭のタイ
    pub head_ties: Vec<HeadTie>,
    pub evts: Vec<PhrEvt>,
}
pub fn recombine_to_internal_format(
    pc: &PhraseComplemented,
    imd: InputMode,
    base_note: i32,
    tick_for_onemsr: i32,
) -> RecombinedPhr {
    let mut pr = PhraseRecombined::new(tick_for_onemsr, base_note, pc.nobar());
    let mut crnt_tick: i32 = 0;
    let mut mes_top: bool = true;
    let mut do_loop = true;

    loop {
        let (nt_val, accia_val) = pc.get_origin(pr.get_and_inc_read_ptr());
        if nt_val.is_none() {
            break;
        }
        let nt = nt_val.unwrap();
        if nt == "|" {
            // 小節線。nobar() のときは小節の区切りとしては使わず、小節冒頭のタイの目印にだけ使う
            if !pr.nobar {
                crnt_tick = pr.update_crnt_tick();
            }
            mes_top = true;
            continue;
        }
        if nt == "LPEND" {
            // 繰り返しなしを示す終端
            do_loop = false;
            break;
        }
        let nt_origin = nt;

        // イベント抽出
        let (note_text, trns) = extract_trans_info(nt_origin);
        if note_text == "$RPT" {
            // complement時に入れた、繰り返しを表す特殊マーク$
            let nt_data = PhrEvt::Info(InfoEvt::gen_repeat(crnt_tick as i16));
            pr.rcmb.push(nt_data);
            pr.last_nt = 0; // closer の判断用の前Noteの値をクリアする -> 繰り返し最初の音のオクターブが最初と同じになる
        } else if txt2seq_dp::available_for_dp(&note_text) {
            // Dynamic Pattern
            let mut ca_ev =
                txt2seq_dp::treat_dyn_ptn(&mut pr, note_text.clone(), base_note, crnt_tick);
            if pr.is_less_than_whole_tick(crnt_tick) {
                let dur = pr.limit_dur(ca_ev.dur() as i32, crnt_tick, true);
                ca_ev.set_dur(dur as i16);
                crnt_tick += dur;
                pr.rcmb.push(ca_ev);
            } else {
                pr.overflow = true;
            }
        } else {
            // Note 処理
            let (notes, note_dur, diff_amp, others, tie_notes) =
                pr.break_up_nt_dur_vel(note_text, crnt_tick, imd);
            let amp = Amp {
                note_amp: diff_amp,
                ..Default::default()
            };
            // 休符と、小節冒頭でないタイ（何も鳴らさない）は、はみ出しても警告しない
            let sounds = notes.iter().any(|nt| match nt {
                NoteNum::Rest => false,
                NoteNum::NoNote => mes_top,
                _ => true,
            });
            if pr.is_less_than_whole_tick(crnt_tick) {
                // add to recombined data (NO_NOTE 含む(タイの時に使用))
                let prm = AddNoteParam {
                    mes_top,
                    dur: pr.limit_dur(note_dur, crnt_tick, sounds),
                    amp,
                    trns,
                    others,
                    tie_notes: tie_pitch_classes(tie_notes, &pc.note_mod),
                };
                let new_notes = if !pc.note_mod.is_empty() {
                    mv_cp_notes(notes, &pc.note_mod)
                } else {
                    notes
                };
                pr.add_note(crnt_tick, new_notes, prm, accia_val);
                crnt_tick += note_dur;
            } else if sounds {
                pr.overflow = true;
            }
        }
        mes_top = false;
    }

    RecombinedPhr {
        whole_tick: pr.adjust_crnt_tick(crnt_tick),
        do_loop,
        nobar: pr.nobar,
        overflow: pr.overflow,
        tie_dot: pr.tie_dot,
        head_ties: pr.head_ties,
        evts: pr.rcmb,
    }
}

//*******************************************************************
#[derive(Clone, Debug)]
struct AddNoteParam {
    mes_top: bool,
    dur: i32,
    amp: Amp,
    trns: TrnsType,
    others: (i16, bool), // (artic, arppeggio)
    tie_notes: Vec<u8>,  // タイで伸ばす音の階名（空なら全部の音）
}
impl Default for AddNoteParam {
    fn default() -> Self {
        AddNoteParam {
            mes_top: false,
            dur: 0,
            amp: Amp::default(),
            trns: TrnsType::Com,
            others: (DEFAULT_ARTIC, false),
            tie_notes: Vec::new(),
        }
    }
}
//*******************************************************************
#[derive(Debug)]
pub struct PhraseRecombined {
    pub rcmb: Vec<PhrEvt>,
    pub last_nt: i32,
    pub base_dur: i32,
    pub read_ptr: usize,
    pub msr: i32,
    pub whole_msr_tick: i32,
    tick_for_onemsr: i32,
    base_note: i32,
    /// nobar(): 小節線で区切らず、音を並べた長さをそのままフレーズの長さにする
    nobar: bool,
    /// 小節からはみ出して、切った音・捨てた音があったか
    overflow: bool,
    tie_dot: bool,
    head_ties: Vec<HeadTie>,
}
impl PhraseRecombined {
    const ACCIACCATURA_LENGTH: i16 = 60;
    fn new(tick_for_onemsr: i32, base_note: i32, nobar: bool) -> Self {
        PhraseRecombined {
            rcmb: Vec::new(),
            last_nt: 0,
            base_dur: DEFAULT_TICK_FOR_QUARTER,
            read_ptr: 0,
            msr: 1,
            whole_msr_tick: tick_for_onemsr,
            tick_for_onemsr,
            base_note,
            nobar,
            overflow: false,
            tie_dot: false,
            head_ties: Vec::new(),
        }
    }
    fn get_and_inc_read_ptr(&mut self) -> usize {
        let r = self.read_ptr;
        self.read_ptr += 1;
        r
    }
    fn update_crnt_tick(&mut self) -> i32 {
        let crnt_tick = self.whole_msr_tick; // 小節頭
        self.whole_msr_tick = self.tick_for_onemsr * self.new_msr(); // 次の小節頭
        crnt_tick
    }
    /// 小節の残りの tick。音価を書かない o や Dynamic Pattern の長さに使う
    /// nobar() のときは、フレーズの頭から今の拍子で数えた小節の残り
    pub fn rest_tick(&self, crnt_tick: i32) -> i32 {
        if self.nobar {
            self.tick_for_onemsr - crnt_tick % self.tick_for_onemsr
        } else {
            self.whole_msr_tick - crnt_tick
        }
    }
    fn is_less_than_whole_tick(&self, crnt_tick: i32) -> bool {
        self.nobar || crnt_tick < self.whole_msr_tick
    }
    /// 小節線を超える音価を、小節線で切る。鳴る音を切ったら overflow を立てる
    /// nobar() のときは切らない
    fn limit_dur(&mut self, dur: i32, crnt_tick: i32, sounds: bool) -> i32 {
        let rest = self.whole_msr_tick - crnt_tick;
        if self.nobar || dur <= rest {
            dur
        } else {
            if sounds {
                self.overflow = true;
            }
            rest
        }
    }
    /// フレーズの長さ。ふつうは最後の小節の終わりまで（音がはみ出しても足さない）
    /// nobar() のときは、最後の音の終わりまで
    fn adjust_crnt_tick(&self, crnt_tick: i32) -> i32 {
        if self.nobar {
            crnt_tick
        } else {
            self.whole_msr_tick
        }
    }
    fn new_msr(&mut self) -> i32 {
        self.msr += 1;
        self.msr
    }
    /// カンマで区切られた単位の文字列を解析し、ノート番号、tick、音量の差分を確定する
    fn break_up_nt_dur_vel(
        &mut self,
        note_text: String, // 分析対象のテキスト
        crnt_tick: i32,    // 現在の tick
        imd: InputMode,    // input mode
    ) -> (Vec<NoteNum>, i32, i16, (i16, bool), Vec<i32>) /*
    (   notes,      // 発音ノート
        dur_tick,   // 音符のtick数
        diff_amp,   // 音量情報
        artic,      // アーティキュレーション情報
        tie_notes   // 小節冒頭のタイ（notes は NoNote）で、伸ばす音の階名（0..11）
    )*/ {
        let rest_tick = self.rest_tick(crnt_tick);
        //  頭にOctave記号(+-)があれば、一度ここで抜いておいて、解析を終えたら文字列を再結合
        let mut ntext1 = note_text;
        let oct = extract_top_pm(&mut ntext1);

        // 階名から始まらない、小節冒頭のタイ
        if let Some(tie) = read_measure_top_tie(&ntext1, self.base_dur, rest_tick) {
            self.base_dur = tie.base_dur;
            self.tie_dot |= tie.dot;
            return (
                vec![NoteNum::NoNote],
                tie.dur,
                0,
                (tie.artic, false),
                tie.notes,
            );
        }

        //  duration 情報、 Velocity 情報の抽出
        let (ntext3, base_dur, dur_tick, artic) = gen_dur_info(ntext1, self.base_dur, rest_tick);
        let (mut ntext4, diff_amp) = extrude_diff_vel(ntext3);

        // 複数音がアルペジオか判断、各音を分離してベクトル化
        let arp = if ntext4.starts_with("$") {
            ntext4.remove(0);
            true
        } else {
            false
        };
        let ntext5 = format!("{}{}", oct, ntext4); // +-の再結合
        let notes_vec = split_notes(ntext5.clone());

        // 階名から Note 番号への変換
        let mut notes: Vec<NoteNum> = Vec::new();
        let mut next_last_nt = self.last_nt;
        let mut first_note: Option<i32> = None; // 和音の最初の音程を記録するため
        for (i, nt) in notes_vec.iter().enumerate() {
            let doremi: i32;
            match imd {
                InputMode::Fixed => {
                    doremi = convert_doremi_fixed(nt.to_string());
                    if i > 0 {
                        break;
                    }
                }
                InputMode::Closer => {
                    if i == 0 {
                        doremi = convert_doremi_closer(nt.to_string(), next_last_nt);
                        if doremi < NO_MIDI_VALUE as i32 {
                            first_note = Some(doremi);
                        }
                    } else {
                        doremi = convert_doremi_upper_closer(nt.to_string(), next_last_nt);
                    }
                }
                InputMode::Upcloser => {
                    doremi = convert_doremi_upper_closer(nt.to_string(), next_last_nt);
                    if i == 0 && doremi < NO_MIDI_VALUE as i32 {
                        first_note = Some(doremi);
                    }
                }
            }
            if doremi < NO_MIDI_VALUE as i32 {
                next_last_nt = doremi;
            }
            notes.push(add_base_and_doremi(self.base_note, doremi));
        }

        // 何も音名が入らなかった時
        if notes.is_empty() {
            notes.push(NoteNum::NoNote);
        } else if notes.len() > 1
            && let Some(first_note_val) = first_note
        {
            // Closer/Upcloser + 和音の時、最初の音を next_last_nt とする
            next_last_nt = first_note_val;
        }
        self.last_nt = next_last_nt; // 次回の音程の上下判断のため
        self.base_dur = base_dur; // 次回の音符のために保存しておく
        (notes, dur_tick, diff_amp, (artic, arp), Vec::new())
    }
    /// 音符を指定して、Recombine に追加する
    fn add_note(
        &mut self,
        tick: i32,
        notes: Vec<NoteNum>,
        prm: AddNoteParam,
        accia: Option<String>,
    ) {
        match notes.len() {
            0 => (),
            1 => {
                match notes[0] {
                    NoteNum::Rest => (),
                    NoteNum::NoNote => {
                        // 小節先頭にタイがあった場合、前の音の音価を増やす
                        if prm.mes_top {
                            self.tie_last_note(tick, &prm);
                        }
                    }
                    _ => {
                        // 単音の入力
                        let note_data = PhrEvt::Note(NoteEvt {
                            tick: tick as i16,
                            dur: prm.dur as i16,
                            note: notes[0],
                            floating: prm.others.1,
                            amp: prm.amp,
                            trns: prm.trns,
                            artic: prm.others.0,
                        });
                        if let Some(accia_str) = &accia {
                            self.add_accia_note(accia_str, &note_data);
                        }
                        self.rcmb.push(note_data);
                    }
                }
            }
            _ => {
                // 和音の入力
                let note_data = PhrEvt::NoteList(NoteListEvt {
                    tick: tick as i16,
                    lens: vec![
                        NoteLen {
                            dur: prm.dur as i16,
                            artic: prm.others.0,
                        };
                        notes.len()
                    ],
                    notes,
                    floating: prm.others.1,
                    amp: prm.amp,
                    trns: prm.trns,
                });
                if let Some(accia_str) = &accia {
                    self.add_accia_note(accia_str, &note_data);
                }
                self.rcmb.push(note_data);
            }
        }
    }
    /// 小節冒頭（tick）のタイで、その直前まで鳴っている音を伸ばす
    /// 前に音がなければ、フレーズ先頭のタイとして残す。音量は、前の音のものを使う
    fn tie_last_note(&mut self, tick: i32, prm: &AddNoteParam) {
        let Some(last) = self
            .rcmb
            .iter()
            .rposition(|e| !matches!(e, PhrEvt::Info(_)))
        else {
            // 前のタイがここまで届いていなければ、つながらない
            let reach: i32 = self.head_ties.iter().map(|t| t.dur).sum();
            if reach == tick {
                self.head_ties.push(HeadTie {
                    dur: prm.dur,
                    artic: prm.others.0,
                    notes: prm.tie_notes.clone(),
                });
            }
            return;
        };
        let top = self.rcmb[last].tick();
        let tied = |note: &NoteNum, dur: i16| {
            let NoteNum::Num(n) = note else { return false };
            top as i32 + dur as i32 >= tick
                && (prm.tie_notes.is_empty() || prm.tie_notes.contains(&(n % 12)))
        };
        let (add, artic) = (prm.dur as i16, prm.others.0);
        match &mut self.rcmb[last] {
            PhrEvt::Note(e) => {
                if tied(&e.note, e.dur) {
                    e.dur += add;
                    e.artic = artic;
                }
            }
            PhrEvt::NoteList(e) => {
                for (note, len) in e.notes.iter().zip(e.lens.iter_mut()) {
                    if tied(note, len.dur) {
                        len.dur += add;
                        len.artic = artic;
                    }
                }
            }
            e => {
                // Dynamic Pattern
                if top as i32 + e.dur() as i32 >= tick {
                    e.set_dur(e.dur() + add);
                    e.set_artic(artic);
                }
            }
        }
    }
    fn add_accia_note(&mut self, accia_str: &str, note_data: &PhrEvt) {
        // 装飾音符の入力
        let accia_str = extract_texts_from_parentheses(accia_str);
        let accia_notes = accia_str.split('@').collect::<Vec<&str>>();
        let acnum = accia_notes.len() as i16;
        for (i, &nt) in accia_notes.iter().enumerate() {
            if !nt.is_empty()
                && let NoteNum::Num(ntval) = note_data.note()
            {
                let accia_value = nt.parse().unwrap_or(0);
                let mut accia_note = note_data.clone();
                accia_note.set_dur(Self::ACCIACCATURA_LENGTH);
                accia_note.set_note(NoteNum::Num((ntval as i32 + accia_value) as u8));
                accia_note
                    .set_tick(accia_note.tick() - Self::ACCIACCATURA_LENGTH * (acnum - i as i16));
                //println!("Added accia note: {:?}", nt);
                self.rcmb.push(accia_note);
            }
        }
    }
}

//*******************************************************************
///  ノート変換指定を抽出する
fn extract_trans_info(origin: String) -> (String, TrnsType) {
    if origin.len() > 2 && &origin[0..2] == ">>" {
        (origin[2..].to_string(), TrnsType::NoTrns)
    } else if !origin.is_empty() && &origin[0..1] == ">" {
        (origin[1..].to_string(), TrnsType::Para)
    } else {
        (origin, TrnsType::Com)
    }
}
/// 文字列の冒頭にあるプラスマイナスを抽出
fn extract_top_pm(ntext: &mut String) -> String {
    let mut oct = "".to_string();
    loop {
        let c = ntext.chars().next().unwrap_or(' ');
        if c == '+' {
            oct.push('+');
            ntext.remove(0);
        } else if c == '-' {
            oct.push('-');
            ntext.remove(0);
        } else {
            break;
        }
    }
    oct
}
fn add_base_and_doremi(base_note: i32, doremi: i32) -> NoteNum {
    if doremi == INVALID as i32 {
        // 休符("x")
        return NoteNum::Rest;
    }
    let mut base_pitch = doremi;
    if doremi < NO_MIDI_VALUE as i32 {
        base_pitch = base_note + doremi;
    }
    NoteNum::Num(base_pitch as u8)
}
/// 音価情報を生成
fn gen_dur_info(mut ntext1: String, bdur: i32, rest_tick: i32) -> (String, i32, i32, i16) {
    let artic = extract_artic(&mut ntext1);

    // 音価伸ばしを解析し、dur_cnt を確定
    let (ntext1, dur_cnt) = extract_o_dot(ntext1.clone());
    if dur_cnt == LAST {
        return (ntext1, bdur, rest_tick, artic);
    }

    // タイを探して追加する tick を算出
    let (tie_dur, bdur_tie, ntext2) = decide_tie_dur(ntext1);

    //  基準音価を解析し、base_dur を確定
    let mut nt: String = ntext2.clone();
    let mut base_dur: i32 = bdur;
    if !ntext2.is_empty() {
        (nt, base_dur) = decide_dur(ntext2, bdur);
    }
    let tick = base_dur * dur_cnt + tie_dur;

    if bdur_tie != 0 {
        base_dur = bdur_tie
    }
    (nt, base_dur, tick, artic)
}
/// 後ろに付いた Articulation を取り出す
fn extract_artic(ntext: &mut String) -> i16 {
    let artic = match ntext.chars().last() {
        Some('~') => 120,
        Some('!') => 50,
        _ => return DEFAULT_ARTIC,
    };
    ntext.pop();
    artic
}
/// 小節冒頭のタイ（階名から始まらない `_`・`.`・`o`）
struct MeasureTopTie {
    dur: i32,
    base_dur: i32,
    artic: i16,
    notes: Vec<i32>, // 伸ばす音の階名（0..11）。書いてなければ空
    dot: bool,       // 音価に、書けない `.` が付いていた
}
fn read_measure_top_tie(ntext: &str, bdur: i32, rest_tick: i32) -> Option<MeasureTopTie> {
    let mut txt = ntext.to_string();
    let artic = extract_artic(&mut txt);
    let mut tie = MeasureTopTie {
        dur: rest_tick,
        base_dur: bdur,
        artic,
        notes: Vec::new(),
        dot: false,
    };
    match txt.chars().next() {
        Some('o') => (),
        Some('.') => tie.dur = bdur * txt.matches('.').count() as i32,
        Some('_') => {
            tie.dot = txt.contains('.');
            let to_end = txt.contains('o');
            let mut sum = 0;
            for t in txt[1..].replace(['.', 'o'], "").split('_') {
                // 音価を書いていなければ、基準音価になる
                let (names, dur) = decide_dur(t.to_string(), tie.base_dur);
                sum += dur;
                tie.base_dur = dur;
                let (names, _) = extrude_diff_vel(names);
                tie.notes.extend(
                    split_notes(names.replace(['+', '-'], ""))
                        .into_iter()
                        .map(|n| doremi_to_notenum(n, 0))
                        .filter(|n| *n != INVALID as i32)
                        .map(|n| n.rem_euclid(12)),
                );
            }
            if !to_end {
                tie.dur = sum;
            }
        }
        _ => return None,
    }
    Some(tie)
}
/// タイで伸ばす音の階名を、mv()・cp() で動かしたあとの階名にする
fn tie_pitch_classes(notes: Vec<i32>, note_mod: &[String]) -> Vec<u8> {
    let notes = notes
        .into_iter()
        .map(|n| NoteNum::Num(DEFAULT_NOTE_NUMBER + n as u8))
        .collect();
    mv_cp_notes(notes, note_mod)
        .into_iter()
        .filter_map(|n| match n {
            NoteNum::Num(n) => Some(n % 12),
            _ => None,
        })
        .collect()
}
fn extract_o_dot(nt: String) -> (String, i32) {
    let mut ntext = nt;
    let mut dur_cnt: i32 = 1;
    if !ntext.is_empty() {
        if let Some('o') = ntext.chars().last() {
            dur_cnt = LAST;
            ntext.pop();
        } else {
            loop {
                if ntext.is_empty() {
                    break;
                }
                if let Some('.') = ntext.chars().last() {
                    dur_cnt += 1;
                    ntext.pop();
                } else {
                    break;
                }
            }
        }
    }
    (ntext, dur_cnt)
}
pub fn decide_tie_dur(ntext1: String) -> (i32, i32, String) {
    let mut tie_dur: i32 = 0;
    let mut rest_str = ntext1;
    let mut bdur_tie: i32 = 0;
    while let Some(num) = rest_str.rfind('_') {
        let tie = rest_str[num + 1..].to_string();
        if !tie.is_empty() {
            let (_ntt, tdur) = decide_dur(tie, 0);
            tie_dur += tdur;
            if bdur_tie == 0 {
                bdur_tie = tdur; // 最後のタイの音価を記録
            }
            rest_str = rest_str[0..num].to_string();
        } else {
            break;
        }
    }
    (tie_dur, bdur_tie, rest_str)
}
pub fn decide_dur(ntext: String, mut base_dur: i32) -> (String, i32) {
    let mut triplet: i16 = 0;
    let mut idx = 1;
    let mut fst_ltr = ntext.chars().next().unwrap_or(' ');
    if fst_ltr == '3' || fst_ltr == '5' {
        triplet = fst_ltr.to_digit(10).unwrap_or(1) as i16;
        fst_ltr = ntext.chars().nth(1).unwrap_or(' ');
    }
    if fst_ltr == '\'' || fst_ltr == 'e' {
        if ntext.chars().nth(1).unwrap_or(' ') == '\'' {
            base_dur = DEFAULT_TICK_FOR_QUARTER * 3 / 4;
            idx = 2;
        } else {
            base_dur = DEFAULT_TICK_FOR_QUARTER / 2;
        }
    } else if fst_ltr == '\"' || fst_ltr == 'v' {
        if ntext.chars().nth(1).unwrap_or(' ') == '\'' {
            base_dur = DEFAULT_TICK_FOR_QUARTER * 3 / 8;
            idx = 2;
        } else {
            base_dur = DEFAULT_TICK_FOR_QUARTER / 4;
        }
    } else if fst_ltr == 'w' {
        if ntext.chars().nth(1).unwrap_or(' ') == '(' {
            if let Some(p) = ntext.find(')') {
                let dur_str = &ntext[2..p];
                if let Ok(dur) = dur_str.parse::<i32>() {
                    base_dur = dur;
                } else {
                    base_dur = DEFAULT_TICK_FOR_QUARTER / 8;
                }
                idx = p + 1;
            } else {
                base_dur = DEFAULT_TICK_FOR_QUARTER / 8;
            }
        } else {
            base_dur = DEFAULT_TICK_FOR_QUARTER / 8;
        }
    } else if fst_ltr == 'q' {
        if ntext.chars().nth(1).unwrap_or(' ') == '\'' {
            base_dur = DEFAULT_TICK_FOR_QUARTER * 3 / 2;
            idx = 2;
        } else {
            base_dur = DEFAULT_TICK_FOR_QUARTER;
        }
    } else if fst_ltr == 'h' {
        if ntext.chars().nth(1).unwrap_or(' ') == '\'' {
            base_dur = DEFAULT_TICK_FOR_QUARTER * 3;
            idx = 2;
        } else {
            base_dur = DEFAULT_TICK_FOR_QUARTER * 2;
        }
    } else {
        idx = 0;
    }
    if triplet != 0 {
        base_dur = (base_dur * 2) / triplet as i32;
        idx = 2;
    }
    let nt = ntext[idx..].to_string();
    (nt, base_dur)
}
pub fn extrude_diff_vel(nt: String) -> (String, i16) {
    const AMP_UP: i16 = 4;
    const AMP_DOWN: i16 = -4;
    let mut ntext = nt;
    let mut diff_amp = 0;
    let mut last_ltr = if !ntext.is_empty() {
        ntext.chars().nth(ntext.len() - 1).unwrap_or(' ')
    } else {
        ' '
    };
    while last_ltr == '^' {
        diff_amp += AMP_UP;
        ntext.pop();
        last_ltr = if ntext.is_empty() {
            ' '
        } else {
            ntext.chars().last().unwrap_or(' ')
        };
    }
    while last_ltr == '%' {
        diff_amp += AMP_DOWN;
        ntext.pop();
        last_ltr = if ntext.is_empty() {
            ' '
        } else {
            ntext.chars().last().unwrap_or(' ')
        };
    }
    (ntext, diff_amp)
}
fn mv_cp_notes(mut notes: Vec<NoteNum>, note_mod: &[String]) -> Vec<NoteNum> {
    for nm in note_mod.iter() {
        if (nm.len() >= 4 && &nm[0..4] == "move") || (nm.len() >= 2 && &nm[0..2] == "mv") {
            let howhigh = extract_anynumber_from_parentheses::<i32>(nm).unwrap_or(0);
            // 全要素を howhigh だけ上げる
            notes.iter_mut().for_each(|n| {
                if let NoteNum::Num(nt) = *n {
                    let nt = (nt as i32 + howhigh)
                        .clamp(MIN_NOTE_NUMBER as i32, MAX_NOTE_NUMBER as i32)
                        as u8;
                    *n = NoteNum::Num(nt);
                }
            });
        } else if (nm.len() >= 4 && &nm[0..4] == "copy") || (nm.len() >= 2 && &nm[0..2] == "cp") {
            let howhigh = extract_anynumber_from_parentheses::<i32>(nm).unwrap_or(0);
            // 全要素を howhigh だけ上げたコピーを追加する
            let new_notes: Vec<NoteNum> = notes
                .iter()
                .map(|n| {
                    if let NoteNum::Num(nt) = *n {
                        let nt = (nt as i32 + howhigh)
                            .clamp(MIN_NOTE_NUMBER as i32, MAX_NOTE_NUMBER as i32)
                            as u8;
                        NoteNum::Num(nt)
                    } else {
                        *n
                    }
                })
                .collect();
            for note in new_notes {
                if !notes.contains(&note) {
                    notes.push(note);
                }
            }
        }
    }
    notes
}

//*******************************************************************
//          convert_doremi
//*******************************************************************
/// 最も近い上側の音を選択
fn convert_doremi_upper_closer(doremi: String, last_nt: i32) -> i32 {
    if doremi.is_empty() {
        return INVALID as i32;
    }
    let last_doremi = get_pure_doremi(last_nt);

    let mut oct_pitch = 0;
    let mut pure_doremi = String::from("");
    for (i, ltr) in doremi.char_indices() {
        if ltr == 'x' {
            return INVALID as i32;
        } else if ltr == '+' {
            oct_pitch += 12;
        } else if ltr == '-' {
            oct_pitch -= 12;
        } else {
            pure_doremi = doremi[i..].to_string();
            break;
        }
    }

    let mut base_note = doremi_to_notenum(pure_doremi, 0);
    if last_doremi > base_note {
        base_note += 12;
    }
    last_nt - last_doremi + base_note + oct_pitch //return
}
/// 最も近い音を選択
fn convert_doremi_closer(doremi: String, last_nt: i32) -> i32 {
    if doremi.is_empty() {
        return INVALID as i32;
    }
    let last_doremi = get_pure_doremi(last_nt);

    let mut oct_pitch = 0;
    let mut pure_doremi = String::from("");
    for (i, ltr) in doremi.char_indices() {
        if ltr == 'x' {
            return INVALID as i32;
        } else if ltr == '+' {
            oct_pitch += 12;
        } else if ltr == '-' {
            oct_pitch -= 12;
        } else {
            pure_doremi = doremi[i..].to_string();
            break;
        }
    }

    let base_note = doremi_to_notenum(pure_doremi, 0);
    let mut diff = base_note - last_doremi;
    if diff <= -6 {
        diff += 12;
    } else if diff > 6 {
        diff -= 12;
    }
    last_nt + diff + oct_pitch // return
}
/// 絶対音高による指定
fn convert_doremi_fixed(doremi: String) -> i32 {
    if doremi.is_empty() {
        return INVALID as i32;
    }
    let mut base_note: i32 = 0;
    let mut pure_doremi = String::from("");
    for (i, ltr) in doremi.char_indices() {
        if ltr == 'x' {
            return INVALID as i32;
        } else if ltr == '+' {
            base_note += 12;
        } else if ltr == '-' {
            base_note -= 12;
        } else {
            pure_doremi = doremi[i..].to_string();
            break;
        }
    }
    doremi_to_notenum(pure_doremi, base_note)
}
pub fn split_notes(txt: String) -> Vec<String> {
    let mut splitted: Vec<String> = Vec::new();
    let mut first_locate: usize = 0;
    let mut plus_flg = false;
    let mut semi_flg = false;
    let mut set_vec = |i: usize| {
        if first_locate < i {
            splitted.push(txt[first_locate..i].to_string());
        }
        first_locate = i;
    };
    for (i, ltr) in txt.char_indices() {
        if ltr == '+' || ltr == '-' {
            if !plus_flg {
                set_vec(i);
            }
            plus_flg = true;
            semi_flg = false;
        } else if ltr == 'd'
            || ltr == 'r'
            || ltr == 'm'
            || ltr == 'f'
            || ltr == 's'
            || ltr == 'l'
            || ltr == 't'
        {
            if semi_flg || !plus_flg {
                set_vec(i);
            }
            plus_flg = false;
            semi_flg = false;
        } else if ltr == 'i' || ltr == 'a' {
            plus_flg = false;
            semi_flg = true;
        } else if ltr == 'x' {
            return vec!["x".to_string()];
        } else {
            set_vec(i);
            return splitted;
        }
    }
    set_vec(txt.len());
    splitted
}
