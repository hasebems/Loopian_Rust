# PC Keyboard による直接演奏機能の設計（2026/12/14）

PC キーボードのキーを押している間だけ、その音を鳴らす機能を加える。
押したら Note On、離したら Note Off を出す。

## 仕様

### 操作

- 直接演奏モードを設け、モードの中でキーを押して鳴らす
    - `directplay`（あるいは `dp`）を入力して Enter でモードに入る。ほかのコマンドと同じくログに残る
    - Esc か、`directplay.off`（あるいは `dp.off`）でモードから出る。出るとき、鳴らしている音をすべて止める
    - モードの中では文字を入力できないので、`directplay.off` はファイルの中でしか使えない
    - ファイルに書いておけば、`!msr()` などで読み込んだときにモードに入る・出る。Esc はファイルに書けないので、出るコマンドも設ける
- モードの中では、下の表のキーと Q・I、Esc だけが働く。文字は入力されず、Enter・Backspace・矢印キー・履歴も働かない
    - ctrl+数字（テンポを遅らせる）は、モードの中でも働く
- モードの中では、入力行のプロンプトを `R1>` から `R1-` に変える（パート名はその時の入力パート）
- Loopian の window がアクティブでなくなったら、直接演奏の音をすべて止める。モードはそのまま
    - 他のアプリに切り替えたときなど、キーを離したイベントが来なくても、音が鳴ったままにならない
    - 同じ理由で、ctrl・shift・Q・I を押していない状態に戻し、ctrl+数字 でテンポを遅らせている途中ならテンポも戻す

### キーと音の対応

| キー | 階名 | base_note からの半音数 |
|---|---|---|
| A | d | 0 |
| W | di | 1 |
| S | r | 2 |
| E | ri | 3 |
| D | m | 4 |
| F | f | 5 |
| T | fi | 6 |
| G | s | 7 |
| Y | si | 8 |
| H | l | 9 |
| U | li | 10 |
| J | t | 11 |
| K | +d | 12 |

- Q を押しながらだと 1 オクターブ下、I を押しながらだと 1 オクターブ上
    - Q と I を両方押しているときは、ずらさない
    - Q・I は押した時点の状態で決める。音を鳴らしている途中で Q・I を押したり離したりしても、鳴っている音は変わらない
- 音程は、その時点の入力パートの base_note（`oct` で変わる）＋ 上の半音数 ＋ キー（`key` で変わる）
    - 移動ドなので、key が D なら A キーは D の音になる
    - base_note の既定値は L1:36, L2:48, R1:60, R2:72, V1/V2:60
- MIDI の出力先・ch は、その時点の入力パートで決める（鍵盤パートは ch1、V1 は ch2、V2 は ch3。Phrase の音と同じ）
- そのパートが Phrase などで鳴っていても、何もしない（重ねて鳴らす）
- 再生中でも停止中でも鳴らせる
- velocity は 100 固定

### Note Off

- Note Off は、Note On のときに送った音番号・ch で送る
    - Note On のあとで key・oct・Q/I・入力パートが変わっても、正しい音が止まる
- キーリピート（押し続けたときに OS が繰り返し送る Pressed）は無視する

## 設計

### 演奏スレッド（elapse）を通す

GUI スレッドから直接 MIDI を送らず、`ElpsMsg` で演奏スレッドへ送り、演奏スレッドが MIDI を出す。理由:

- MIDI 送信（`MidiTx`）は演奏スレッドの `ElapseStack` が持っている。GUI から送るには `MidiTx` を `Mutex` で共有するか、出力ポートをもう一つ開く必要がある。前者は演奏スレッドのノート送信にロックが入り、後者はポート選択（`midi_out` の 1/2 振り分け、LED 出力）の作りを二重に持つことになる
- 演奏スレッドに、必要なものがそろっている
    - 現在のキー（`ElapseStack::current_key`。`key` コマンドで即座に変わる）
    - 同じ音の重なりの管理（`inc_key_map` / `dec_key_map`）。Phrase と同じ音を鳴らしたとき、`set.samenote` の扱いが Phrase の音と同じになる
    - 画面のノート表示（`inc_key_map` が `UiMsg::NoteUi` を送る）。直接演奏の音もグラフィックに出る
- 遅れはほとんど増えない。演奏スレッドは `recv_timeout` で待っているので、メッセージが来ればすぐ起きる。チャンネル 1 回ぶんの遅れ（µs 程度）しか足されない

キー入力から発音までの遅れは、GUI 側のキー取得のほうが大きい。キーイベントはフレームごと（垂直同期で約 16.7ms ごと）にまとめて処理されるため、最大で 1 フレームぶん遅れる。これは elapse を通すかどうかと関係なく起こる。

### メッセージ

`ElpsMsg` に 1 つ足す。

```rust
Direct(MsgDirect),

pub enum MsgDirect {
    NoteOn(i16, u8),  // part, note（key を足す前の音番号）
    NoteOff(i16, u8), // part, note（NoteOn と同じ値）
    AllOff,           // 直接演奏の音をすべて止める
}
```

- key は演奏スレッドで足す。GUI 側は key を知らない（`indicator_key_stock` は表示用の文字列）
- 演奏スレッドは、Note On ごとに (part, 受け取った note) → (送った音番号, ch) を覚えておき、Note Off ではそれを使う。Note On のあとで key が変わっても、正しい音が止まる
- `periodic()` はメッセージを受けると `reschedule_all()` を呼ぶが、`Direct` は Elapse の予定を変えないので呼ばない

### GUI 側（`cmd/input_txt.rs`）

- 直接演奏の状態を持つ `DirectPlay`（新しいファイル `cmd/direct_play.rs`）を作り、`InputText` が持つ
    - モードの中か
    - 押しているキー → 送った (part, note) の対応
    - Q・I を押しているか
- `one_command` で `directplay` / `dp`（完全一致）を受けてモードに入り、`directplay.off` / `dp.off` を受けて出る。手入力の行も、ファイルから読み込んだ行も `one_command` を通る。モードは `InputText` が持つので、`LoopianCmd`（`cmdparse.rs`）には渡さない
- モードの中では、`key_pressed` / `key_released` を `DirectPlay` に渡し、Esc と ctrl+数字 のほかは今までの処理に回さない。文字入力もしない
- ctrl の押下状態の管理は今までのまま（シフトと数字キー以外のどのキーを離しても `ctrl_pressed` を false にする）
    - この回避策は、Karabiner で左 ctrl+H/J/K/L を矢印キーに変えているとき、ctrl を離したイベントが Loopian から見てずれるためのもの（コメントの「カーソルKeyに使うと Ctrl Released が反応しないため」）
- window がアクティブでなくなったときの処理
    - `main.rs` で、Bevy の `WindowFocused`（`focused: false`）を、そのフレームのキー入力のあとに `KeyInput::FocusLost` としてキュー（`KEY_INPUT_QUEUE`）に入れ、キー入力と同じ順番で `InputText` に渡す
    - `InputText` は、ctrl・shift の押下を解除し、`DirectPlay` から `AllOff` を送り（Q・I も解除）、`riten_sent` なら `set_riten(0)` を送る
- 入力パートの base_note は `SeqDataStock` から取る（getter を足す）
- キーリピートを見分けるため、`KeyInput::Pressed` に repeat のフラグを足す（Bevy の `KeyboardInput::repeat` をそのまま渡す）。文字入力のリピートは今までどおり効かせる
- プロンプトの表示（`graphic/draw_graph.rs`）は、`InputText` からモードの中かを読んで変える

### 演奏スレッド側（`elapse/stack_elapse.rs`）

- `parse_elps_msg` で `Direct` を受け、Note On / Off を出す
    - 出し方は `GenericNote` と同じ: `inc_key_map` → `midi_out` / `midi_out2`、Note Off は `dec_key_map` が `Last` のときだけ送る
    - MIDI ch は `midi_ch()` で、入力パートの `InstPart` から決める
    - 音域外（`MIN_NOTE_NUMBER`〜`MAX_NOTE_NUMBER` の外）は鳴らさない
- `AllOff` で、覚えている音をすべて止める

## 入力行を ASCII に限る

直接演奏とは別の、もとからある不具合の修正。

### 問題

ASCII 以外の文字が入力行に入ると、2 文字目の入力や Backspace でアプリが落ちる。
入力行のカーソル位置 `input_locate` は文字数で数えているが、`String::insert` / `remove` / `insert_str` の位置はバイト数で指定する。2 バイト以上の文字が入ると両者がずれ、文字の途中の位置に挿入・削除しようとしてパニックする。
例: macOS（ABC 配列）で shift+option+Q を押すと Œ（UTF-8 で 2 バイト）が入り、もう一度押すと落ちる。

### 対応

Loopian の書式は ASCII だけなので、入力行に入る文字を ASCII に限る。入力行の文字列が変わる経路すべてで、ASCII 以外の文字を捨てる。

- キー入力の文字（`exclusion_condition` で ASCII 以外を除く）
- ctrl+V の貼り付け
- 履歴の呼び出し（↑↓）。ファイルから転送したコマンドも履歴に入るので、ファイルに ASCII 以外が書かれていると入り得る
- `!rd(n)` による自動入力（`FileAction::SetInputText`）

option+文字（å など）も ASCII 以外なので入らなくなる。

## マニュアル

`doc/manual.md` / `doc/manual_en.md` の ctrl+数字 の項の近くに、直接演奏の操作（`directplay` / `dp`、Esc、キーと階名の対応、Q・I、velocity 100）を足す。
キーボードによっては同時に押せるキーの組み合わせに制限があり、和音で一部の音が鳴らないことがある、とも書く。
書かれていなかった ctrl+V（貼り付け）も足す。

## 実装（2026/12/15）

設計どおりに実装した。

- `common/lpnlib.rs`: `MsgDirect` と `ElpsMsg::Direct`
- `elapse/stack_elapse.rs`: `direct()` で Note On / Off / AllOff を出す。鳴らしている音は `direct_notes` に覚える
- `cmd/direct_play.rs`（新規）: `DirectPlay`。モードの中か、キーと音の対応、Q・I、鳴らしているキーを持ち、送る `MsgDirect` を返す
- `cmd/input_txt.rs`
    - `dp` / `directplay` でモードに入る。モードの中のキーは `key_pressed_in_direct_mode()` で扱う
    - ctrl+数字 の処理を `ctrl_digit_pressed()` に切り出し、モードの中と外で使う
    - `KeyInput::FocusLost` で押下状態を解除し、音を止める
    - ASCII 以外を捨てる（`exclusion_condition`、`only_ascii()`）
- `main.rs`: `KeyInput::Pressed` にキーリピートのフラグを渡す。`WindowFocused`（`focused: false`）を、そのフレームのキー入力のあとに `KeyInput::FocusLost` としてキューに入れる
- `graphic/draw_graph.rs`: モードの中はプロンプトを `R1-` にする
- `cmd/seq_stock.rs` / `cmd/cmdparse.rs`: 入力パートの base_note の getter
- マニュアル（日英）: 直接演奏と、書かれていなかった ctrl+V（貼り付け）を足した

### 確かめたこと

- `cargo build` は警告なし、`cargo test` は全件通る
- `test/test_direct_play.rs`
    - キーと音の対応、Q・I（両方押し、途中で離した場合）、モードを出たとき・アクティブでなくなったときの AllOff
    - 入力パート・`set.oct` に base_note が従うこと
    - キー入力から `dp` + Enter でモードに入り、鳴らし、キーリピートを無視し、文字が入らず、Esc で出て音が止まること
    - ASCII 以外の文字（Œ）を続けて打っても落ちず、入力行に入らないこと
- 実際にキーを押して鳴らすことは、まだ確かめていない

## `!` なしのコマンドに変更（2026/12/15）

`!directplay` / `!dp` を、`directplay` / `dp` に変えた。`!` なしにすると、ファイルに書いておき、`!msr()` などで読み込んだときにモードに入れられる。
ファイルには Esc を書けないので、モードから出るコマンド `directplay.off` / `dp.off` を足した。Esc でも今までどおり出られる。

- `input_txt.rs`: `non_logged_command` から `one_command` に移した。ほかのコマンドと同じく履歴・ログに残る
- 上の仕様・設計・マニュアルも直した
- `test/test_direct_play.rs`: `set_command`（ファイルから読み込んだ行と同じ経路）で `dp` で入り、`dp.off` で出て音が止まることを足した
- `cargo test` は全件通る

## 確かめること

- 実機で、モードの出入り・鳴ること・離すと止まること・他のアプリに切り替えると止まること
- 実機で、shift+option+Q などで ASCII 以外の文字を打っても、入力されず落ちないこと
- Windows では試せていない
