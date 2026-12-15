# nasne API 調査メモ

このページは調査の起点です。**以下のエンドポイントは引き継ぎ資料にある候補で、実機での存在・動作は未検証です。** HTTP メソッド、query/body、レスポンス、エラーコードを推測だけで確定しません。

## 調査候補

| ポート候補 | パス候補 | 用途 | 順序 |
| --- | --- | --- | --- |
| 64210 | `/status/boxNameGet`、`/status/boxStatusListGet` | 本体名・状態 | Phase 1 |
| 64210 | `/status/HDDListGet`、`/status/HDDInfoGet?id=0` | HDD 一覧・容量 | Phase 1 |
| 64210 | `/status/channelListGet` | チャンネル | Phase 2 |
| 64220 | `/recorded/titleListGet` | 録画一覧 | Phase 2 |
| 64220 | `/schedule/reservedListGet` | 予約一覧 | Phase 2 |
| 64220 | `/schedule/conflictListGet` | 競合（意味・取得可否も要確認） | Phase 2 |
| 64220 | `/schedule/reservedInfoCreate`、`/schedule/reservedInfoDelete` | 予約作成・取消 | Phase 3、実機への書き込みは要許可 |

番組表・検索・録画失敗情報の取得方法は未調査です。外部 RPC のサービス名と nasne 側のエンドポイントは同一とは限りません。

## 検証結果に残すこと

機能ごとのメモをこのディレクトリに追加し、次の情報を記録します。

- 出典 URL と確認日。公開実装の調査、合成 mock の確認、実機観測を区別する。
- 観測した機種・ファームウェアと検証日。未観測なら未検証と明記する。
- HTTP メソッド・ポート・パス、query/body、レスポンス構造、単位・時刻、ページネーション。
- HTTP 成功時を含む機器エラーの意味、欠損・未知値・機種差、タイムアウト時の扱い。
- 合成 fixture と対応するテストのパス、未確認事項。

接続情報のない状態でネットワーク探索しません。実機は所有者が許可した機器に限定し、書き込み試験には明示許可を得ます。公開するサンプルは合成データとし、生レスポンス・録画履歴・EPG 実データ・接続先情報をコミットしません。

## 参照先

引き継ぎ資料に挙がっていた調査先です。このセットアップでは内容・動作・ライセンスの確認は行っていません。利用時に確認し、コードのコピーを前提にしません。

- [node-nasne](https://github.com/naokiy/node-nasne)
- [nasne-wrapper](https://github.com/mtane0412/nasne-wrapper)
- [nasne_exporter](https://github.com/hatotaka/nasne_exporter)
- [nasne exporter の解説](https://qiita.com/hatotaka/items/87293490643e90f61852)
