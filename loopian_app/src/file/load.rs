//  Created by Hasebe Masahiko on 2025/12/07.
//  Copyright (c) 2025 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//
use super::lpn_file::*;
use crate::common::txt_common::*;
use std::fs;
//*******************************************************************
//      LoadBuffer Struct
//*******************************************************************
pub struct LoadBuffer {
    file_name: String,
    loaded_text: Vec<String>, //ファイルからロードされたテキスト
}
impl LpnFile for LoadBuffer {}
impl LoadBuffer {
    pub fn new() -> Self {
        Self {
            file_name: String::new(),
            loaded_text: Vec::new(),
        }
    }
    /// ファイル名の取得・設定・クリア
    pub fn get_file_name(&self) -> Option<String> {
        if self.file_name.is_empty() {
            None
        } else {
            Some(self.file_name.clone())
        }
    }
    pub fn set_file_name(&mut self, fname: String) {
        self.file_name = fname;
    }
    pub fn clear_file_name(&mut self) {
        self.file_name = String::new();
    }
    /// .lpn ファイルをロードする
    pub fn load_lpn(&mut self, path: Option<&str>) -> bool {
        let fp_string = self.gen_lpn_file_name(self.file_name.clone(), path);
        let fp = self.path_str(&fp_string);
        match fs::read_to_string(fp) {
            Ok(content) => self.set_text(&content),
            Err(_err) => {
                self.loaded_text = Vec::new();
                println!("Can't open a file");
            }
        };
        !self.loaded_text.is_empty()
    }
    pub fn is_empty(&self) -> bool {
        self.loaded_text.is_empty()
    }
    /// ファイルの内容から、読み込む行を取り出す
    pub fn set_text(&mut self, content: &str) {
        // コメント、過去の 2023.. が書かれた行、load、空行は読み込まない
        self.loaded_text = content
            .lines()
            .filter(|l| !l.is_empty() && !["//", "20", "!l"].iter().any(|p| l.starts_with(p)))
            .map(|l| l.to_string())
            .collect();
    }
    /// .lpn ファイルから !rd(num): data 形式の行を読み込み、data 部分を返す
    pub fn read_line_from_lpn(&self, _path: Option<&str>, num: usize) -> Option<String> {
        if self.loaded_text.is_empty() {
            println!("No file loaded");
            return None;
        }

        for line in self.loaded_text.iter() {
            if line.starts_with("!rd(")
                && let Some((key, value)) = line.split_once(':')
                && extract_number_from_parentheses(key) == Some(num)
            {
                return Some(value.to_string());
            }
        }
        println!("No !rd({}) in {}", num, self.file_name);
        None
    }
    /// ファイル内で !blk() を使ったデータにおいて、
    /// 指定された block から、データの再生開始場所を調べ、
    /// そこから block が終わるまでのデータを返す
    pub fn get_loaded_blk(&self, selected_blk: &str) -> Vec<String> {
        let mut txt_this_time: Vec<String> = Vec::new();
        let mut idx: Option<usize> = None;
        let blk_or = |ctxt: &str| ctxt.len() > 5 && ctxt[0..5] == *"!blk(";

        let arg_input = selected_blk.trim().split(',').collect::<Vec<&str>>();
        let selected_blk = arg_input[0];
        println!("Arg Input: {:?}", arg_input);

        // 先頭を探す
        let mut arguments: Vec<&str> = Vec::new();
        for crnt in self.loaded_text.iter().enumerate() {
            let ctxt = crnt.1;
            if blk_or(ctxt) {
                let argument = extract_texts_from_parentheses(ctxt);
                arguments = argument.split(',').collect::<Vec<&str>>();
                if arguments[0] != selected_blk {
                    continue;
                }
                // 見つかった
                idx = Some(crnt.0 + 1);
                break;
            }
        }

        if arguments.is_empty() {
            // ブロックが見つからなかった
            return txt_this_time;
        }
        let generics_num = arguments.len() - 1;
        let generics_args = if generics_num > 0 {
            &arguments[1..]
                .iter()
                .map(|arg| arg.split('=').collect::<Vec<&str>>())
                .collect::<Vec<Vec<&str>>>()
        } else {
            &Vec::new()
        };

        // デバッグ表示
        println!("Block: {}", selected_blk);
        println!("Generics: {}", generics_num);
        for ga in generics_args.iter() {
            if ga.len() == 2 {
                println!("  {} = {}", ga[0], ga[1]);
            } else {
                println!("  {}", ga[0]);
            }
        }

        // ここから txt_this_time に記録
        if let Some(start_idx) = idx {
            for ctxt in self.loaded_text.iter().skip(start_idx) {
                if blk_or(ctxt) || ctxt.is_empty() {
                    // 次のブロック、あるいは空行
                    break;
                } else {
                    txt_this_time.push(ctxt.clone());
                }
            }
        }

        // generics 引数の置換
        for ga in generics_args.iter().enumerate() {
            for line in txt_this_time.iter_mut() {
                if line.contains(ga.1[0]) {
                    // 置換
                    let to_str = if arg_input.len() - 1 > ga.0 {
                        arg_input[ga.0 + 1]
                    } else if ga.1.len() == 2 {
                        ga.1[1]
                    } else {
                        ""
                    };
                    *line = line.replace(ga.1[0], to_str);
                }
            }
        }

        txt_this_time
    }
    /// 最初の !msr() より前の行と、!msr() ごとの (小節, 次の !msr() までの行) に分ける。
    /// !blk() と !rd() の行は除く
    pub fn split_by_msr(&self) -> (Vec<String>, Vec<(i32, Vec<String>)>) {
        let mut head: Vec<String> = Vec::new();
        let mut blocks: Vec<(i32, Vec<String>)> = Vec::new();
        let mut in_blk = false;
        for txt in self.loaded_text.iter() {
            if txt.starts_with("!msr(") {
                in_blk = false;
                let msr = extract_number_from_parentheses(txt).unwrap_or(0);
                blocks.push((msr as i32, Vec::new()));
            } else if txt.starts_with("!blk(") {
                in_blk = true;
            } else if !in_blk && !txt.starts_with("!rd(") {
                match blocks.last_mut() {
                    Some((_, lines)) => lines.push(txt.clone()),
                    None => head.push(txt.clone()),
                }
            }
        }
        (head, blocks)
    }
}
