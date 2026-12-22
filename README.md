# Life Manager

GitHub の Issue でタスクを管理し、git の作業を画面で見ながら覚えるためのデスクトップアプリ（Windows）です。Android の試用版もあります。

- どの操作でも、実際に動く git のコマンドが出ます（ボタンに乗せたときと、動かしたあとの知らせに）。ステージ、コミット、ブランチなどの意味はマニュアルにあります。
- データ（Issue・マイルストーン・ラベル・設定）は GitHub のリポジトリに置きます。アプリを消しても残ります。
- GitHub のアカウントがなくても、この PC だけで使えます。タスクと日誌は、あとから GitHub へ移せます。
- ターミナルのコマンド `lifemanager` でも操作できます。AI にタスクの管理を頼むこともできます。
- チームで使えます。リーダーがリポジトリに招待し、メンバーはそれぞれ自分の GitHub アカウントでログインします。

## 入れ方

1. [Releases](https://github.com/y0zrin/LifeManager/releases/latest) から `Life Manager_x.x.x_x64-setup.exe` を落として実行します。
2. 起動して **GitHub でログイン** を押します（GitHub のアカウントがなければ **GitHub で作る** から）。
3. **チームを作る**・**招待を受ける**・**個人で使う** から選びます。

GitHub を使わないときは、2. で **📁 GitHub なしで使う（この PC だけ）** を押して、作品のフォルダを選びます。

新しいバージョンが出ると、アプリの上に知らせが出ます（設定 → その他 の「バージョン」からも確かめられます）。

## できること

| まとまり | 画面 |
|---|---|
| ホーム | オーバービュー（タスクの数・メンバーの今・チームのペース）、ヒストリー（チームの仕事・今日のあなた・あなたがすること・チームの動き） |
| タスク | 作業をする（Issue を選ぶ → ブランチで作業してコミット・プッシュ → 完了。プルリクとマージも）、タスク一覧（表示するタスク・見積もり・まとめて直す）、ボード（未整理・着手済み・確認待ち。下の机に置くと自分の担当）、マイルストーン（スプリント・見本の計画）、ルーチン、日誌（自分とメンバーの日誌・明日の予定）、ガント |
| リポジトリ | ブランチ、全体図、プルリク（レビュー・マージ）、Actions（直す順に積んだ山）、リリース |
| 設定 | 接続（準備のチェックリスト・チーム・招待）、タスク（見積もりの単位・ボードの区画・ラベル）、通知（Discord・予定・イベント）、表示（テーマ 10 種類・言語）、トークン、その他 |

画面は日本語・英語・中国語（簡体字、繁体字）で出せます（設定 → 表示 の「言語」）。GitHub に書く文とマニュアルは日本語です。

## ターミナルから使う

Windows 版をインストールすると、コマンド `lifemanager`（短い別名は `lm`）も入ります。ログインはアプリのものを使うので、先にアプリで **GitHub でログイン** しておきます。

```
lifemanager project list
lifemanager issue list --repo 持ち主/リポジトリ --assignee @me
lifemanager issue create --repo 持ち主/リポジトリ --title "敵の動きを直す"
```

全部のコマンドは `lifemanager commands`、使い方は `lifemanager issue --help` のように調べます。マージや削除など、元に戻せない操作は、`--yes` を付けるまで実行しません。

Claude Code を使っている PC には、使い方の手順（スキル）も入るので、「Life Manager で自分のタスクを見せて」のように頼めます。ほかの AI には、`lifemanager guide` を実行して、表示された手順に従うように伝えてください。

## マニュアル

アプリの上のバーの **？**（F1 でも）で、今の画面の章から開きます。**設定 → その他 → マニュアルを開く** からも開けます（ファイルは [`life-manager/src-tauri/resources/manual.html`](life-manager/src-tauri/resources/manual.html)）。

6 つの部に分かれています: はじめる ／ ホーム ／ タスクを管理する ／ git で作業する（PC） ／ GitHub でチームと作る ／ 設定と困ったとき。

## チームで使う

- **リーダー**: リポジトリに Life Manager（GitHub App）を入れ、設定 → 接続 の **案内をコピー** でメンバーに参加の案内を送ります。届いた GitHub の名前を貼って **招待を送る** と招待できます。
- **メンバー**: 自分の GitHub アカウントで **GitHub でログイン** し、届いた招待を受けます。
- 2 人以上で続けて使うときは、GitHub の Organization（無料）がおすすめです。

くわしくは、マニュアルの「チームで使う（管理者向け）」と「だれが何をするか（アカウント・トークン・許可）」を見てください。学校などでトークン（Fine-grained token）を使うときの入れ方も、そこにあります。

## 開発

- 技術: Tauri 2（Rust）＋ React 19 / TypeScript ＋ Vite。GitHub REST API。トークンは OS のキーチェーンに置きます。
- 開発: `cd life-manager` → `npm install` → `npm run tauri dev`
- 確かめる: `npx tsc --noEmit`（型）、`cargo test`（`life-manager/src-tauri` で。Rust のテスト）
- リリース: `release.bat`（バージョンを上げて、署名つきでビルドし、`latest.json` を作る）。鍵とトークンの扱いは [`docs/04_keys_and_tokens.md`](docs/04_keys_and_tokens.md)、変わったことは [`docs/release-notes/`](docs/release-notes/) にあります。
- Android: `npm run tauri android build`
