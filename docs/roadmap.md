# ロードマップ

すべて未着手です。チェックは実装・検証が済んだときに更新し、mock 検証と実機検証を区別します。各フェーズで必要になった設定・依存・CI を追加します。

## Phase 0 — RPC の疎通と開発基盤

次に着手する段階です。nasne 実機なしで検証できます。

- [ ] 最小の unary RPC の proto を用意し、Buf で Rust／TypeScript を生成する。生成物の扱いとツールのバージョンを固定する。
- [ ] `connectrpc` の最小サーバーに Rust gRPC client とブラウザの Connect-ES client から接続する。未実装の機器機能を返す stub は作らない。
- [ ] PoC の結果を ADR に記録する。不成立なら tonic + tonic-web と gRPC-Web transport を検証し、REST や必須の外部 Gateway で代替しない。
- [ ] 実際に使う Cargo／TS workspace、ツール設定、lockfile を追加し、README にセットアップ・生成・起動手順を記載する。
- [ ] CI に Rust の fmt／clippy／test、Buf の lint／生成差分確認、TS の typecheck／build を追加する。契約の比較基準ができたら `buf breaking` も追加する。

**完了条件:** 同じ proto から生成した両言語の client がサーバーを呼べる。クリーンな checkout から生成・検証を再現できる。採用 RPC 実装とその制約が記録されている。

## Phase 1 — 本体状態・容量の読み取りを一通りつなぐ

- [ ] SDK の本体名・状態・HDD 取得を実装する。[API 調査メモ](protocol/README.md)に根拠・未確認事項を残し、合成 fixture／mock を用意する。
- [ ] SDK で正常・欠損・未知値・機器エラー・HTTP エラー・タイムアウト・不正 JSON を確認する。実装するページネーションには上限のテストを付ける。
- [ ] Device／Storage の RPC を実装する。候補は `ListDevices`、`GetDeviceStatus`、`GetStorageInfo`。設定済み機器の解決、入力制限、認証・認可、エラー変換を検証する。
- [ ] MCP の `get_device_status`／`get_storage_info` を RPC 経由で実装する。Tool discovery、読み取り専用、RPC 障害応答、stdio とログの分離を検証する。
- [ ] Web に本体状態・容量・障害時の表示を追加する。型検査・ビルドと RPC 接続を確認する。
- [ ] Exporter に `nasne_up`、容量（total／used／free bytes）、取得時間・最終成功時刻を追加する。機器停止・復旧、単位・ラベル、API からの独立性を検証する。
- [ ] Compose で mock と各コンポーネントを起動し、README に確認手順を追加する。

**完了条件:** mock の値が API・MCP・Web・Exporter に届く。mock 停止時は API が適切な RPC エラーを返し、Exporter は `nasne_up=0` を出す。API を停止しても Exporter は動く。各コンポーネントを個別ビルドでき、CI が通る。実機未検証の範囲が明記されている。

## Phase 2 — 参照機能の拡張

- [ ] チャンネル、録画一覧、予約一覧を、取得方法を確認できた順に SDK → API → 利用側へ追加する。
- [ ] 番組表と検索を調査し、`SearchPrograms` を実装する。時刻・タイムゾーン、検索条件、ページネーションを確認する。
- [ ] 競合・録画失敗情報の取得可否と意味を調べ、確認できた機能だけを公開する。

**完了条件:** 追加機能に取得根拠と正常・異常系の検証がある。未確認の機能を実装済みとしない。複合処理の共有が必要なら Core を切り出す。

## Phase 3 — 予約作成・取消

- [ ] `CreateReservation`／`CancelReservation`、重複・競合チェック、操作後の再取得による結果確認を実装する。外部クライアントとの競合も扱う。
- [ ] read-only を初期値にし、書き込みの明示的な有効化、サーバー側の権限確認、操作ログを実装する。MCP の read／write／destructive を区別する。
- [ ] 失敗・応答不明・競合を mock で検証する。実機への書き込み試験は許可を得てオプトインで実施する。

**完了条件:** 権限のない書き込みは拒否され、応答不明時に同じ操作を無条件に繰り返さない。録画削除は別途設計する。

## Phase 4 — 配布と運用

- [ ] 各バイナリ・Web 静的ファイル・独立 OCI イメージを配布可能にし、linux amd64/arm64 と Compose を検証する。
- [ ] GHCR／Releases の公開手順、依存・ライセンス確認、セキュリティ報告手順、バージョン管理を整える。
- [ ] 必要なら Helm と Kubernetes／Cloudflare Tunnel の運用例を追加し、使用する通信経路を実際に検証する。

**完了条件:** 文書化した手順で導入・更新できる。特定の Homelab 構成を要求しない。レジストリへの公開や実環境へのデプロイは別途明示的に実施する。

## 将来・未決定

自動録画 Controller（放送時間変更・特番による録画漏れ対策を含む）、録画ルール永続化、複数機器、EPG 共有キャッシュ、MCP 単独利用、CLI は必要になった段階で設計します。DB・イベント基盤は先行導入しません。

認証方式とリモート MCP 互換性、Tunnel 越しの各プロトコル、非公開 API の機種差・利用条件は未確認です。関連する機能の実装時に確認し、設計判断・調査メモへ反映します。
