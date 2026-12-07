//  Created by Hasebe Masahiko on 2025/10/09.
//  Copyright (c) 2025 Hasebe Masahiko.
//  Released under the MIT license
//  https://opensource.org/licenses/mit-license.php
//

use crate::common::lpnlib::*;

pub fn complement_pedal(input_text: String) -> Vec<String> {
    if let Some(n2) = input_text.find(']')
        && let Some(n1) = input_text[..n2].find('[')
        && n1 < n2
    {
        let inner_text = &input_text[n1 + 1..n2];
        let mut dt = inner_text.to_string();
        if inner_text.ends_with("//") {
            dt.pop();
            dt.pop();
            dt += "LPEND";
        }
        // `!` が見つかったら、直後に `/` を挿入（全ての `!` に対して）
        // let modified_text = inner_text.replace("!", "!/");
        let mut parts = dt
            .split("/")
            .map(|s| s.trim().to_string())
            .collect::<Vec<String>>();
        // 前後の部分を追加
        let mut result = Vec::new();
        result.append(&mut parts);
        return result;
    }
    println!(">>>complement_pedal: empty!");
    Vec::new()
}
/// 小節・拍のまま、記号ごとにイベントにする。拍数は鳴らすときの拍子で決まるので、ここでは拍数で切らず、
/// 同じ状態が続く記号も省かない。鳴らすときに、拍子に入らない拍の記号を捨て、状態が変わるものだけを出す
/// （記号を捨ててから展開したのと同じになる）。whole_tick は、tick_for_onemsr で数えた長さ
pub fn recombine_to_internal_format_pedal(
    raw: &[String],
    tick_for_onemsr: i32,
) -> (i32, bool, Vec<PhrEvt>) {
    let mut result = Vec::new();
    //do_loop
    let mut do_loop = true;
    let mut raw_vec = raw.to_vec();
    if raw_vec.last().map(|s| s.contains("LPEND")).unwrap_or(false) {
        do_loop = false;
        if let Some(last) = raw_vec.last_mut() {
            *last = last.replace("LPEND", "");
        }
    }
    for (i, s) in raw_vec.iter().enumerate() {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            continue;
        }
        result.extend(pedal_in_one_msr(trimmed, i as i16));
    }
    (raw_vec.len() as i32 * tick_for_onemsr, do_loop, result)
}
fn pedal_in_one_msr(segment: &str, msr: i16) -> Vec<PhrEvt> {
    #[cfg(feature = "verbose")]
    println!("Analyzing pedal segment: {}", segment);
    let mut result = Vec::new();
    let mut beat = 0;

    for c in segment.chars() {
        let position = match c {
            '_' => PedalPos::Full,
            '-' => PedalPos::Half,
            '*' => PedalPos::Off,
            ',' => {
                // 拍間で瞬間的に離す
                push_pedal_event(&mut result, msr, (beat - 1).max(0), false, PedalPos::Off);
                continue;
            }
            ';' => {
                // 拍間で瞬間的にハーフにする
                push_pedal_event(&mut result, msr, (beat - 1).max(0), false, PedalPos::Half);
                continue;
            }
            _ => continue, // 無視する文字
        };
        push_pedal_event(&mut result, msr, beat, true, position);
        beat += 1;
    }

    // `!` で終わらない小節は、最後の拍の終わりで離す。最後の拍がどこかは、鳴らすときの拍子で決まる。
    // `!` で終わる小節は、そのときの状態のまま次の小節へ続ける
    if !segment.ends_with('!') {
        push_pedal_event(&mut result, msr, PEDAL_MSR_END, false, PedalPos::Off);
    }
    result
}
fn push_pedal_event(
    result: &mut Vec<PhrEvt>,
    msr: i16,
    beat: i16,
    front: bool,
    position: PedalPos,
) {
    #[cfg(feature = "verbose")]
    println!(
        "Pedal at msr {}, beat {}{}: {:?}",
        msr,
        beat,
        if front { "(f)" } else { "(r)" },
        position
    );
    result.push(PhrEvt::Damper(PedalEvt {
        msr,
        beat,
        front,
        position,
    }));
}
