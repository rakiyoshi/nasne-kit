# 構成と設計判断

以下は実装の目標であり、現在稼働する構成ではありません。

## 接続経路

```text
AI ──MCP──> nasne-mcp ──RPC──┐
Browser ───────Connect───────┼──> nasne-api ──> nasne-sdk ──HTTP/JSON──> nasne
External client ──gRPC───────┘
Prometheus ──scrape──> nasne-exporter ────────> nasne-sdk
```

SDK は共有ライブラリです。API と Exporter がそれぞれ組み込み、nasne に直接接続します。Exporter は API の稼働に依存しません。MCP と Web は API 経由とし、ブラウザから nasne に直接接続しません。

## コンポーネント

パスは追加予定の場所です。最初の機能が動く段階で作成します。

| コンポーネント | 予定パス | 責務・最初の機能 |
| --- | --- | --- |
| SDK | `crates/nasne-sdk/` | nasne 固有の通信・データ形式・機種差・エラーを隠蔽。本体状態と HDD 容量を型付きで取得 |
| Protobuf 契約 | `proto/nasne/v1/` | 外部 API 契約の唯一の正。まず Device／Storage の unary RPC |
| Rust 生成型 | `crates/nasne-proto/` | proto から生成する型・サービス定義。手編集しない |
| API | `apps/api/` | Device ID から設定済み機器を解決。認証・認可、入力検証、SDK の結果と RPC の型・エラーを変換 |
| MCP | `apps/mcp/` | RPC を呼ぶ薄い adapter。最初は本体状態・容量の読み取り専用 Tool。stdio／Streamable HTTP を順次検証 |
| Web | `apps/web/` | React SPA。本体状態・容量とエラーを表示。静的配信可能とする |
| TypeScript client | `packages/api-client/` | proto からの生成型と RPC client の接続設定 |
| Exporter | `apps/exporter/` | SDK 直結の Prometheus `/metrics`。機器疎通と容量を公開 |
| テスト用データ・サーバー | `tests/fixtures/`、`tests/mock-nasne/` | 合成データだけで成功・障害・復旧を再現 |
| 起動例 | `deploy/compose/` | mock を含む独立コンポーネントの起動例 |

番組検索、重複防止、競合判定などの複合処理は、まず API の application/service module に置きます。共有が必要になったら `crates/nasne-core/` に切り出します。SDK は RPC／MCP／Web の型や利用者の録画方針に依存させません。

## 決めた方針と検証が必要な候補

| 状態 | 判断 |
| --- | --- |
| 採用方針 | Public monorepo、Rust 中心。既存の MIT ライセンスを維持 |
| 採用方針 | 外部業務 API は Protobuf + Buf によるスキーマ駆動の ConnectRPC／gRPC。REST は追加しない。health/readiness/metrics 用 HTTP は可 |
| 採用方針 | 初期は読み取り専用、DB 不要。CLI、Core、Controller は必要になってから追加 |
| 採用方針 | Cargo workspace。Web 追加時に必要なら Bun workspace。各バイナリ・OCI イメージを独立配布し、Compose を先行 |
| 候補 | Rust: Tokio、reqwest、serde、thiserror、tracing。MCP: 公式 Rust SDK `rmcp`。Metrics: `prometheus-client` 等 |
| 要 PoC | Rust RPC は `connectrpc` を第一候補とし、不成立なら理由を残して tonic + tonic-web を検討 |
| 候補 | Web: TypeScript、React、Vite、Bun。RPC は Connect-ES／Protobuf-ES。fallback 時は gRPC-Web transport |
| 未決定 | 依存・ツールのバージョン、生成方法、RPC の詳細、設定名、認証方式。採用時に検証して記録 |
| 後続 | linux amd64/arm64、GHCR、必要なら Helm。k3s／Argo CD／Cloudflare Tunnel は任意の運用例 |

重要な判断を変更・確定するときは、背景・選択肢・理由・検証結果を `docs/adr/` に記録します。RPC PoC の結果が最初の記録対象です。

## 実装時に守る境界

- SDK は再利用可能な HTTP client を持つ。タイムアウト、レスポンスサイズ、ページ数、同時接続数を有界にし、HTTP 成功時も機器固有のエラーを確認する。未知フィールド・enum を扱い、意味のある欠損をゼロに置換しない。書き込みの応答不明時は盲目的に再試行しない。
- SDK の通信 DTO、SDK の公開モデル、外部 Protobuf 契約を必要に応じて分け、API 境界で変換する。proto は field number を再利用せず、削除時は reserved、enum の 0 は UNSPECIFIED とする。時刻・容量・ページネーションは Rust／TS 双方で検証する。
- API は任意 URL を受け付けず、設定済み Device ID を使う。リダイレクトも制限し、内部ネットワークへの意図しないアクセスを防ぐ。外部エラーに内部 IP や生レスポンスを出さない。
- ローカル待受を安全な初期値とする。外部公開には TLS とサーバー側の認証・認可を設ける。MCP の Tool annotation や UI だけで権限を制御しない。Streamable HTTP は認証・Origin・セッションを検証するまで外部公開しない。stdio のログは stderr に出し、番組テキストを命令として扱わない。
- Web は同一 origin での配信を優先する。Tunnel 越しの Connect／MCP とネイティブ gRPC は、それぞれ疎通を検証する。
- Exporter の `nasne_up` は機器の疎通を示し、Prometheus 自身の `up` と区別する。取得失敗時の古い値を最新値として出さない。番組名・番組 ID をラベルにしない。容量は bytes、時間は seconds を使う。
- 実機の調査は所有者が許可した機器に限定する。通常 CI は実機に接続しない。予約作成・取消・削除を含む実機への書き込み試験は明示許可が必要。
