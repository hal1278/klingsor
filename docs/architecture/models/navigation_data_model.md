# Navigation Data Model

この文書は normalized broadcast navigation data, ephemeris selection and switching, transmission timing and signal phase consistency, and LNAV message generation の settled contract と不変条件を定義する.

個別の Rust struct field, bit layout, 関数 signature の正本は実装コードと Rustdoc とし, この文書では再定義しない.

## Scope

navigation data model は `klingsor-nav` が所有する放送航法データと, `klingsor-rinex`・`klingsor-waveform`・`klingsor-engine` との横断契約を定義する.

current scope の対象は GPS/QZSS L1 C/A LNAV である.

## Usage Separation And Data Scope

衛星状態の計算 (`SignalBlockStateProvider`) と航法メッセージの生成 (`CodeSynthesisInputProvider`) は独立した用途であり, `klingsor-engine` 側では外部ファイル形式に依存せず正規化済み `Arc<BroadcastNavigationData>` をそれぞれ受け取る (`BroadcastEphemerisProviderSpec` と `NavigationMessageSpec`).

- 単一のルート `NavigationData` 派生階層は導入しない.
- `BroadcastNavigationData` は放送航法データの正規化済み集合を表し, SP3 精密暦や TLE などの非放送軌道データは含めない. 将来の非放送軌道データは独立した横並びの型と対応する provider family として追加する.
- GPS/QZSS LNAV の個別レコード型は `LnavEphemeris` とする (`Entry` suffix は付けない). GPS と QZSS は共通の型で表し, フィールド名・単位は MRTKLIB `eph_t` を基準に情報欠損する項目 (`sat`, `toe`/`toc`/`ttr`, `flag`, `fit`, `tgd`) のみ型を分離する. コンステレーション差は型内の値 (`SatelliteId`, `LnavFitInterval` 等) と評価器・エンコーダ側で扱う.
- `BroadcastNavigationData` のアクセサはメッセージ種別ごとに明示し (`lnav_ephemerides` 等), 将来の他メッセージ形式追加時に破壊的変更を起こさない.
- current scope で状態計算と航法メッセージ生成が同一の航法ソースを参照する場合, 呼び出し側 (`klingsor-cli` 等) が `klingsor-rinex` で 1 回だけ正規化し, 同じ `Arc<BroadcastNavigationData>` を両仕様へ渡して共有する.

## Normalization, Time Semantics, And Deduplication

RINEX 3.0x (`G`, `J`) および RINEX 4.0x (`EPH Gxx LNAV`, `EPH Jxx LNAV`) は同一の `LnavEphemeris` へ正規化する. mixed RINEX ファイル内の他コンステレーションや非 LNAV レコードは対象外として読み飛ばす. RINEX ヘッダの電離層・UTC・うるう秒パラメータは current scope の必須要件に含めない.

- **衛星識別子**: PRN 番号の範囲と RINEX satellite id (`Gxx`, `Jnn` → `192 + nn`) の変換規約は `domain_model.md` に従う. RINEX 入力ではゼロ埋め (`G05`, `J02`) に加えて先頭空白の 1 桁表記 (`G 5`, `J 2`) も受け入れる.
- **時刻と連続 GPS week**: `toc`, `toe`, 任意の `ttr` は `GpstTime` で保持する. 連続 GPS week は `toe` から一意に導出し重複保持しない. RINEX の `gps_week` は非負の連続 GPS week を要求し, 10-bit wrap の暗黙補完は行わない. `toe_s` は finite かつ `[0, 604800)` を要求し, `|toe - toc| <= 302_400 s` を検査する. `ttr` の空欄および RINEX 不明値 (`0.9999E9`, `.999999999999E+09`) は版・コンステレーションによらず `None` とする. それ以外で `ttr` が存在する場合は, `ttr_s` が finite かつ `[-604_800, 1_209_600)` であることを検査したうえで `toe` 基準の半週 (`±302_400 s`) へ週解決する (MRTKLIB `adjweek` 互換).
- **欠損と `0` の区別**: 空欄になり得る項目 (`ttr`, `tgd`, `fit`, `flag`) は `Option` で保持し, 欠損を暗黙に `0` 補完しない. `tgd` の空欄は QZSS のみ `None` (IS-QZSS-PNT の使用不可ビット列 `10000000` に対応) とし, GPS では validation error とする. `fit` は GPS の時間数 (`Hours`) と QZSS の 1-bit フラグ (`Flag`) を型で区別する. GPS は finite `> 0.0` を `Hours` (ただし RINEX 3.02 の厳密な `1` は `Hours(6.0)`), `0.0` または空欄を `None`, 負値・非有限を validation error とする. QZSS は厳密な `0` を公称 2 h (`Flag(false)`), 厳密な `1` を拡張 >2 h (`Flag(true)`), 空欄を `None`, RINEX 3.02 に限り `0`/`1` 以外の finite 正値を警告付きで `None`, それ以外を validation error とする.
- **厳密バリデーションと責務分離**: `klingsor-rinex` は RINEX バージョン, 生の数値, 空欄を暗黙の丸め・切り捨て・`0` 埋めなしに解釈し, 形式固有の変換 (衛星識別子変換, RINEX 不明 `ttr` sentinel, RINEX 3.02 の `fit` 規約等) を担う. `LnavEphemeris` の不変条件検証・LNAV 量子化ベースの重複排除・URA 変換は `klingsor-nav` が所有し, 外部形式に依存しない. 軌道・時計・存在する `tgd` は finite を要求し (RINEX の `sqrt(A) > 0` から長半径 `a = (sqrt(A))^2` [m] を求め `a` も finite `> 0`, `0 <= e < 1`), 離散フィールド (`iode`, `iodc`, `svh`, `code`, `flag`) は厳密な整数かつ範囲内であることを要求する. `(iodc & 0xFF) == iode` を必須とする. RINEX の `sv_accuracy` [m] は非負 finite を要求し, IS-GPS-200 上限表 (MRTKLIB `uraindex` 互換) で 4-bit `sva` (`0..=15`) へ正規化する. `svh != 0` のレコードも正規化時には破棄せず保持する.
- **重複排除と矛盾検出**: 重複キーは `(sat, toe, iode, iodc)` とする.
  - 軌道・時計・`tgd` の実数フィールドは, 同一の LNAV 量子化整数値へ丸められる差までを一致とみなし (値に差があれば警告), 異なる整数値になる差は validation error とする (`tgd` の `Some` と `None` の不一致も validation error とし, 両方 `None` は一致とみなす).
  - 必須離散フィールド (`toc`, `svh`, `sva`, `code`) は完全一致必須とし, 不一致は validation error とする.
  - 任意メタデータ (`fit`, `flag`) で片方が `Some`・片方が `None` の場合は `Some` を採用して統合し警告を出す. 両方 `Some` で値が異なる場合は validation error とする.
  - 代表レコードは最早の `ttr` (`Some` 優先, 同率時は先頭) を採用する.

## Satellite State Computation

信号に対する衛星状態は `klingsor-nav` が次の 2 段階で提供する.

1. **選択**: `SignalSpec` と SV 送信時刻から, 適用する放送暦を 1 つ選ぶ. 信号に対応する航法メッセージ種別を解決し, `Ephemeris Selection And Switching` の規則を適用する.
2. **評価**: 選んだ放送暦を任意の時刻で評価し, ECEF の位置と速度, 衛星時計誤差, 時計ドリフトを返す.

- 選択と評価を分離し, 1 つのブロックの両端を同じ放送暦で評価できるようにする.
- 状態計算の呼び出し側は軌道形式を扱わない. 選んだ放送暦は不透明な値であり, 同じ値かどうかの比較でエフェメリス切替を検出する.
- 信号に依存するのは航法メッセージ種別と群遅延だけであり, 軌道と時計の評価は信号に依存しない.
- 選んだ放送暦は, 評価結果とは別に要求信号の群遅延 (ない場合は欠損) と SV health を提供する.
- 速度と時計ドリフトは軌道・時計式の解析微分とする. 速度は回転する ECEF 軸に対する微分である.
- `fit` は選択だけを制限し, 有効区間外の時刻の評価はエラーにしない (ブロック端点と光時間の反復は区間をわずかに超え得る). Kepler 方程式の非収束, 表現できない時刻, 非有限の結果は明示エラーとする.
- LNAV 生成は同じ LNAV 選択関数を使い, `LnavEphemeris` レコードを直接読む.

## Transmission Timing, Satellite Clock, And Phase Consistency

current scope (固定受信機, 受信機時計バイアス/ドリフト 0, 大気遅延なし) の物理時刻と位相は次の関係を満たす.

- **GPST 受信時刻 ($t_{\mathrm{rx}}$)**: `start_time` と `(BlockSpec, BlockEpoch.first_sample_index)` から厳密に導出する.
- **幾何送信時刻 ($t_{\mathrm{tx}}$)**: `Inertial` 上の光時間方程式 $t_{\mathrm{tx}} = t_{\mathrm{rx}} - \tau_{\mathrm{geom}}$ の解とする (Sagnac 効果は frame model により包含される).
- **L1 C/A 衛星信号送信時刻 ($t_{\mathrm{sv,L1}}$)**: $t_{\mathrm{sv,L1}} = t_{\mathrm{tx}} + \Delta t_{\mathrm{sv}}(t_{\mathrm{tx}}) - T_{GD}$. `tgd = None` (QZSS 使用不可) の場合は警告を出して $T_{GD} = 0$ として扱う (ブロックを跨ぐ重複警告の抑制は呼び出し側の責務とする).
- **時計補正と $T_{GD}$ の分離**: `klingsor-nav` のエフェメリス評価は相対論補正 $\Delta t_r$ を含み $T_{GD}$ を含まない衛星時計誤差 $\Delta t_{\mathrm{sv}}$ (および相対論ドリフト込みの時計ドリフト) と, `tgd: Option<f64>` を分離して返す (MRTKLIB `eph2pos` と整合し, 群遅延の二重適用を防ぐ).
- **コード位相・LNAV ビット・コードドップラー**: L1 C/A コード位相と 20 ms LNAV ビット位置は同じ $t_{\mathrm{sv,L1}}$ (`GpstTime` の整数演算) から導出する. `WaveformSynthesizer` は provider family によらず $f_{\mathrm{code,rx}} = f_{\mathrm{code}} (1 + f_d / f_{\mathrm{L1}})$ のコードドップラーを適用する.
- **キャリア位相と $T_{GD}$**: scenario `start_time` $t_0$ を基準とする $t_{\mathrm{rx}}$ における複素 IF キャリア位相 (cycles) は次で定義し, $(f_{\mathrm{L1}} - f_{\mathrm{LO}})(t_{\mathrm{rx}} - t_0)$ を長時間実行でも精度劣化なく計算する. コード群遅延である $T_{GD}$ はキャリア位相へ加えない.
  $$\phi_{\mathrm{IF}}(t_{\mathrm{rx}}) = (f_{\mathrm{L1}} - f_{\mathrm{LO}})(t_{\mathrm{rx}} - t_0) - f_{\mathrm{L1}}\left(\tau_{\mathrm{geom}}(t_{\mathrm{rx}}) - \Delta t_{\mathrm{sv}}(t_{\mathrm{tx}})\right) \pmod 1$$
- **ブロック平均ドップラー (1 次モデル)**: `BroadcastEphemeris` はブロック先頭 $t_{\mathrm{rx},k}$ と次ブロック先頭 $t_{\mathrm{rx},k+1}$ (間隔 $T_b$) の遅延・時計差分からブロック区間平均ドップラーを次で計算する.
  $$f_{d,k} = -f_{\mathrm{L1}} \frac{(\tau_{\mathrm{geom},k+1} - \Delta t_{\mathrm{sv},k+1}) - (\tau_{\mathrm{geom},k} - \Delta t_{\mathrm{sv},k})}{T_b}$$
  エフェメリス切替が起きない区間では, これによりブロック境界の厳密なキャリア位相連続性 (および $T_{GD}$ 不変時のコード位相連続性) が保たれる.

## Ephemeris Selection And Switching

LNAV エフェメリス選択は `klingsor-nav` の単一の純粋・決定的関数として一元化する. 30 秒フレーム境界の規約は LNAV 専用として閉じ込め, 将来の他メッセージ方式 (CNAV, CNAV-2 等) のフレーミングを制約しない.

- **選択時刻と 30 秒フレーム揃え**: 選択の時間軸は $t_{\mathrm{sv,L1}}$ とし, 所属する 30 秒 LNAV フレーム先頭 (`frame_start_lnav(t_sv_l1)`) へ整数切り下げした時刻 $t_{\mathrm{sel}}$ で評価する. これにより前ブロック状態に依存せず, 同一 30 秒フレーム途中での `IODE`/`IODC` 切替を構造的に防ぐ. 光時間計算時は $t_{\mathrm{rx}}$ で仮選択して $t_{\mathrm{sv,L1}}$ を求め, 選択結果が変わった場合のみ 1 回再評価する. $t_{\mathrm{rx}}$ で有効候補がない場合は, 最後のフレームの受信中であり得るため, 光時間より長い 1 s だけ前の時刻で仮選択する. 適用するレコードは常に $t_{\mathrm{sv,L1}}$ での選択で決める.
- **有効区間 (`fit`)**: $|t_{\mathrm{sel}} - t_{\mathrm{oe}}| \le \Delta t_{\mathrm{half}}$ を満たす候補のみ有効とする. GPS は `Hours(h)` なら `±(h / 2)`, `None` なら公称 `±7200 s`. QZSS は `Flag(false)` または `None` なら公称 `±3600 s`, `Flag(true)` なら保守的に `±7200 s` とする. 有効候補が 0 件の場合は外挿せず明示エラーとする.
- **順位付けとタイブレーク**: 主基準は $|t_{\mathrm{sel}} - t_{\mathrm{oe}}|$ 最小 (MRTKLIB `seleph` 互換; `ttr <= t_sel` は必須フィルタにしない). ファイル順に依存しない決定的なタイブレーク順は「より新しい `toe` → `ttr <= t_sel` を満たす最大 `ttr` → 最小の `Some(ttr)` → 最大 `iodc` → 最大 `iode`」とする.
- **SV health 方針**: 候補選定は時刻とタイブレークのみで行う (unhealthy 時に古い healthy レコードへ黙ってフォールバックしない). current scope では, 設定された信号に対して `svh != 0` のレコードが選ばれても実行を止めず, 警告を出したうえでそのまま軌道・時計評価および LNAV 符号化を行う. ブロックを跨ぐ重複警告の抑制は呼び出し側 (provider 側) の責務とする.
- **切替境界の扱いと連続性**:
  - エフェメリス切替が起きない区間では, ブロック平均ドップラーによりブロック境界のキャリア/コード位相連続性を保つ (定常時は端点評価キャッシュを再利用してよい).
  - 切替境界では, 状態生成はブロック先頭フレームで選んだ $E_k$ でブロック両端 ($t_{\mathrm{rx},k}$, $t_{\mathrm{rx},k+1}$) を評価し, 暦の段差による偽ドップラースパイクを防ぐ.
  - 次ブロックで選択エフェメリスが変わった場合 ($E_{k+1} \neq E_k$) は, 旧エフェメリスの端点評価キャッシュを破棄して $E_{k+1}$ で新規評価する (物理的な暦・時計・$T_{GD}$ の微小段差は次ブロック先頭で反映される).
  - ブロックが 30 秒フレーム境界を跨ぐ場合でも, LNAV 生成は各 20 ms ビットが属する 30 秒フレームごとに選択を解決する. 状態生成と LNAV 生成が同一の `BroadcastNavigationData` を共有する場合, 同一の選択評価時刻に対して同じ選択関数を呼ぶことにより一致を保証する (30 秒境界を跨ぐ単一ブロック内では, LNAV 側の境界後ビットが先行して新フレームへ切り替わり, 状態生成は次ブロックで切り替わる).

## LNAV Message Generation

LNAV メッセージ生成は IS-GPS-200 および IS-QZSS-PNT に準拠する.

- **SF1–3 マッピング**: `WN` (10 bit) は現在放送中 30 秒フレームの連続 GPS week `mod 1024` とする. 実数パラメータは IS-GPS-200 のスケーリング (IS-GPS-200 の $\pi$ を使用) で量子化し, ビット幅超過や 16 秒グリッド外の `toc`/`toe` はサイレント丸め・飽和せず明示エラーとする. 角度も $2\pi$ の巻き戻しをせず, $+\pi$ へ丸められる値は範囲外とする. `AODO` は `0x1F`, SF1 予約ビットは `0`, `fit = None` は `0`, `tgd = None` (QZSS) は使用不可ビット列 `10000000` (`0x80`) とする. QZSS の `tgd` の値がこのビット列へ量子化される場合は明示エラーとする. `flag = None` は QZSS では `1` (IS-QZSS-PNT-006 Section 4.1.2.3 で `1` に固定), GPS では明示エラーとする.
- **TLM / HOW**: TLM プリアンブルは固定値 `0x8B` とし, 時刻依存項目である HOW の `TOW-count` (「次の 6 秒サブフレーム先頭時刻」の 6 秒カウント, `mod 100_800`) と `subframe_id` (`1..=5`) は $t_{\mathrm{sv,L1}}$ から整数演算で求める.
- **SF4–5 ポリシー (current scope)**: 正規 TLM / HOW と, GPS は IS-GPS-200 Dummy SV (`data_id = 1`, `sv_id = 0`), QZSS は IS-QZSS-PNT-006 Table 4.1.2-2 の test mode (`data_id = 3`, `sv_id = 0`; 利用者はその subframe を使わない) および alternating `1`/`0` パターン＋正規パリティを出力し, 意図しないアルマナック・電離層・UTC 情報を注入しない.
- **パリティ連鎖と独立生成**: IS-GPS-200 Hamming `(32, 26)` パリティに従い, 各サブフレームの Word 2 と Word 10 が `(D29 = 0, D30 = 0)` で終わるよう調整ビットを解決する. これにより全サブフレームの Word 1 入力 `(D29*, D30*)` は常に `(0, 0)` となり, 任意の `start_time` から前状態なしで連続生成できる.
- **BPSK 極性**: データビット `0 -> +1.0`, `1 -> -1.0` とする.

## Reference Validation

独立オラクルとして MRTKLIB を用いる (RTKLIB は使用しない). fixture 生成手順や検証ツールの配置は `../../implementation/runtime_binding.md` に従う.

このモデルが満たすべき受入不変条件は次である.

- 衛星時計誤差 $\Delta t_{\mathrm{sv}}$ は $T_{GD}$ を含まない形で MRTKLIB `eph2pos` と直接比較可能であること.
- 同じレコードに対する MRTKLIB `eph2pos` との差は, 位置が $2 \times 10^{-7}$ m 以下, 衛星時計誤差が $10^{-19}$ s 以下であること.
- 速度と時計ドリフトは位置と時計誤差の中心差分 (刻み $\pm 0.125$ s) と比較し, 差が $2 \times 10^{-6}$ m/s 以下, $5 \times 10^{-19}$ s/s 以下であること (MRTKLIB `ephpos` の 1 ms 前進差分は基準として粗い).
- 選択は MRTKLIB と比較せず, 上記の規則に対する test で確認する (MRTKLIB `seleph` は有効区間とタイブレークが異なる).
- 生成した LNAV SF1–5 の全ワードが MRTKLIB `decode_word` のパリティ検査を通過すること.
- SF1–3 を MRTKLIB `decode_frame` でデコードした結果が元 `LnavEphemeris` と 1 LSB 以内で一致すること.
- SF4–5 が `decode_word` を通過し, 意図しないアルマナック・電離層・UTC パラメータを書き換えないこと.
- 最終的な追尾・LNAV 復調・PVT が PocketSDR (`pocket_trk`) で成立すること.
