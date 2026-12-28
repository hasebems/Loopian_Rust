//  Created by Hasebe Masahiko on 2026/03/21.
//  Copyright (c) 2026 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use super::load::*;
use crate::common::txt_common::*;

pub enum FileAction {
    /// 履歴にだけ入れる（`!h`）
    AddHistory(Vec<String>),
    /// 最初の `!msr` より前の行を実行し、`!msr` のブロックを小節の予定に入れる
    LoadTune {
        head: Vec<String>,
        blocks: Vec<(i32, Vec<String>)>,
    },
    RunRawCommands(Vec<String>),
    SetInputText(String),
    SetMeasure(i16),
    ClearEngineData,
}

pub struct FileCommandPlan {
    pub actions: Vec<FileAction>,
    pub notice: Option<FileNotice>,
}

pub enum FileCommandResult {
    NotHandled,
    Handled(FileCommandPlan),
}

pub enum FileNotice {
    LoadedFromFile(String),
    NoFile,
    LoadFailed,
    AllDataCleared,
    NoSuchBlock,
    NoData,
    NoSuchMeasure,
    NoFileLoaded,
}

pub struct LoadSession {
    load_buffer: LoadBuffer,
}

impl LoadSession {
    pub fn new() -> Self {
        Self {
            load_buffer: LoadBuffer::new(),
        }
    }
    pub fn clear(&mut self) {
        self.load_buffer.clear_file_name();
    }
    /// ファイルを読む代わりに、内容を渡す
    pub fn set_text(&mut self, file_name: String, content: &str) {
        self.load_buffer.set_file_name(file_name);
        self.load_buffer.set_text(content);
    }
    pub fn has_file_name(&self) -> bool {
        self.load_buffer.get_file_name().is_some()
    }
    pub fn set_file_name(&mut self, file_name: String) {
        self.load_buffer.set_file_name(file_name);
    }
    pub fn read_line_from_lpn(&self, path: Option<&str>, num: usize) -> Option<String> {
        self.load_buffer.read_line_from_lpn(path, num)
    }
    pub fn get_loaded_blk(&self, blk_name: &str) -> Vec<String> {
        self.load_buffer.get_loaded_blk(blk_name)
    }
    fn load_file(&mut self, path: Option<&str>) -> FileNotice {
        match self.load_buffer.get_file_name() {
            Some(file_name) if self.load_buffer.load_lpn(path) => {
                FileNotice::LoadedFromFile(file_name)
            }
            Some(_) => FileNotice::LoadFailed,
            None => FileNotice::NoFile,
        }
    }
    fn load_tune(&self) -> FileAction {
        let (head, blocks) = self.load_buffer.split_by_msr();
        FileAction::LoadTune { head, blocks }
    }
    pub fn handle_file_command(&mut self, itxt: &str, path: Option<&str>) -> FileCommandResult {
        if itxt.starts_with("!l") || itxt.starts_with("!load") {
            let fnx = split_by('.', itxt.to_string());
            if fnx.len() >= 2 {
                self.set_file_name(fnx[1].clone());
            }
            return FileCommandResult::Handled(FileCommandPlan {
                actions: Vec::new(),
                notice: Some(self.load_file(path)),
            });
        }

        if itxt.starts_with("!h") || itxt.starts_with("!history") {
            let fnx = split_by('.', itxt.to_string());
            if fnx.len() >= 2 {
                self.set_file_name(fnx[1].clone());
            }
            let mut actions: Vec<FileAction> = Vec::new();
            let notice = self.load_file(path);
            if matches!(notice, FileNotice::LoadedFromFile(_)) {
                self.clear();
                actions.push(FileAction::AddHistory(self.load_buffer.split_by_msr().0));
            }
            return FileCommandResult::Handled(FileCommandPlan {
                actions,
                notice: Some(notice),
            });
        }

        if itxt == "!clear" || itxt == "!clr" || itxt == "!c" {
            self.clear();
            return FileCommandResult::Handled(FileCommandPlan {
                actions: vec![FileAction::ClearEngineData],
                notice: Some(FileNotice::AllDataCleared),
            });
        }

        if itxt.starts_with("!r") || itxt.starts_with("!rd") || itxt.starts_with("!read") {
            let num = if itxt.contains('(') {
                extract_number_from_parentheses(itxt).unwrap_or(0)
            } else if itxt.len() >= 3 {
                itxt[2..].parse::<usize>().unwrap_or(0)
            } else {
                0
            };
            let mut actions: Vec<FileAction> = Vec::new();
            if let Some(cmd) = self.read_line_from_lpn(path, num) {
                actions.push(FileAction::SetInputText(cmd));
            }
            return FileCommandResult::Handled(FileCommandPlan {
                actions,
                notice: None,
            });
        }

        if itxt.starts_with("!blk(") {
            let blk_name = extract_texts_from_parentheses(itxt);
            let loaded_blk = self.get_loaded_blk(blk_name);
            if loaded_blk.is_empty() {
                return FileCommandResult::Handled(FileCommandPlan {
                    actions: Vec::new(),
                    notice: Some(FileNotice::NoSuchBlock),
                });
            }
            return FileCommandResult::Handled(FileCommandPlan {
                actions: vec![FileAction::RunRawCommands(loaded_blk)],
                notice: None,
            });
        }

        if itxt.starts_with("!msr(") {
            let (actions, notice) = match extract_number_from_parentheses(itxt) {
                None => (Vec::new(), Some(FileNotice::NoSuchMeasure)),
                Some(_) if self.load_buffer.is_empty() => (Vec::new(), Some(FileNotice::NoData)),
                Some(msr) => (
                    vec![self.load_tune(), FileAction::SetMeasure(msr.max(1) as i16)],
                    None,
                ),
            };
            return FileCommandResult::Handled(FileCommandPlan { actions, notice });
        }

        if itxt == "!transmit" || itxt == "!t" {
            let (actions, notice) = if self.has_file_name() {
                (vec![self.load_tune()], None)
            } else {
                (Vec::new(), Some(FileNotice::NoFileLoaded))
            };
            return FileCommandResult::Handled(FileCommandPlan { actions, notice });
        }

        FileCommandResult::NotHandled
    }
}
