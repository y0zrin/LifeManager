---
name: lifemanager
description: Life Manager（LM）のタスク・日誌・ボード・プルリクエストなどを、コマンド lifemanager で読む・書く手順。「LM のタスクを見せて」「タスクにして」「LM で閉じて」「日誌に書いて」など、Life Manager で管理しているものを読み書きする時に使う。
---

# Life Manager をコマンドで使う

`lifemanager`（短い名前は `lm`）は、アプリ Life Manager と同じ処理をターミナルから呼ぶコマンドです。
タスクは GitHub の Issue なので、`gh` で書くと、アプリが付けるラベルや日程の印が抜けます。Life Manager で管理しているものは、このコマンドで読み書きしてください。

## 始める前の確認

```
lifemanager status
```

- 「ログインしていません」と出たら、作業を止めて、使う人に「Life Manager を開いて、GitHub でログインしてください」と伝えます。ログインは人が画面で行います。トークンを聞いたり、ファイルから探したりしないでください。
- `lifemanager` が見つからないときは、`"$LOCALAPPDATA/Life Manager/lifemanager.exe"` を使います（インストールしたあとに開いたターミナルなら、名前だけで動きます）。

## 使い方の調べ方

```
lifemanager commands
lifemanager issue --help
lifemanager issue create --help
lifemanager commands --json
```

順に、全部のコマンド、分野ごとの説明、1 つのコマンドの説明、引数まで入った JSON です。コマンドやオプションの名前を推測しないで、ここで確認してください。

## 決まり

- どのプロジェクトかは、毎回 `--repo OWNER/REPO` で指定します。名前は `lifemanager project list` で表示します。GitHub を使わない、この PC だけのプロジェクトは `_local/名前` と書きます。どのプロジェクトか分からないときは、使う人に確認します。
- 結果は標準出力に、案内とエラーは標準エラー出力に出ます。結果を読み取るときは `--json` を付けます。
- 終了コードは、0 成功、1 失敗、2 使い方の誤り、3 `--yes` が必要、の 4 つです。
- 3 で終わったコマンドは、まだ何も変えていません。元に戻せないか、ほかの人に影響する操作なので、出てきた文を使う人に見せて、よいと言われてから、同じコマンドに `--yes` を付けて実行します。自分の判断で `--yes` を付けないでください。
- 担当や `--to`、コメントの `@` には、GitHub のユーザー名を書きます。使う人がニックネームで言ったときは、`lifemanager team nickname` の一覧でユーザー名を確認します。
- コマンドで書き込んでも、チームの Discord には通知されません。ほかのメンバーに見てほしいときは、コメントに `@ユーザー名` を入れます。Discord に送るのは `notice send`・`notice test`・`journal send` です。
- 書き込みは、使う人が頼んだものだけにします。公開のリポジトリでは、タスクの題・本文・コメントをだれでも読めます。
- 失敗したときに、そのまま何度もやり直さないでください。先に `issue show` などで今の状態を確認します（届いていたのに返事だけが来なかった場合、同じタスクが 2 つできます）。

## タスクの作業を進める

コードを変える作業は、`git` を直接使わずに `work` のコマンドで始めて終えます。ブランチの名前・担当・状態がアプリの「作業をする」とそろうので、ほかのメンバーの画面にも作業中と表示されます。

```
lifemanager project folder --repo OWNER/REPO
lifemanager git clone OWNER/REPO --to 親のフォルダ
lifemanager work start 12 --repo OWNER/REPO
lifemanager git commit --repo OWNER/REPO --all --message '要約' --issue 12
lifemanager issue check 12 '終わった項目' --repo OWNER/REPO
lifemanager git push --repo OWNER/REPO
lifemanager pull create --repo OWNER/REPO --head ブランチ --closes 12
```

- 1 行目で、作業フォルダ（クローンしてある場所）を表示します。`git clone` は、作業フォルダが決まっていないときだけ実行します。ファイルは、作業フォルダの中で直接書き換えます。
- `work start` が作るブランチの名前は、結果と `work status` に出ます。ブランチには「作業開始しました」のコミットが 1 つ付きます。
- プルリクを作ったら、番号と URL を使う人に伝えて、いったん止まります。マージとブランチの削除は、使う人がよいと言ってから行います（どちらも `--yes` が必要です）。

```
lifemanager pull merge 34 --repo OWNER/REPO
lifemanager work drop-branch --repo OWNER/REPO
```

- 途中で終えるときは `work stop 12`、ほかの人に渡すときは `work hand-over 12 --to 名前` です。どちらも、続きのブランチをタスクのコメントに残します。
- 作業の報告は `issue comment 12` で書きます。書き間違えたら、`issue show 12 --comments` でコメントの番号を確認して、`issue edit-comment 12 コメントの番号` で編集します（自分のコメントに限ります。プルリクの会話は `pull edit-comment`）。
- 競合したら、`git conflicts` で場所を読み、ファイルを直してから `git resolve ファイル --edited`、最後に `git continue` を実行します。どちらの中身を残すか決められないときは、使う人に確認します。

## この PC だけのプロジェクト

```
lifemanager project create-local 名前 --folder フォルダ --git-init
lifemanager work start 12 --repo _local/名前
lifemanager git commit --repo _local/名前 --all --message '要約' --issue 12
lifemanager work back --repo _local/名前
lifemanager git merge ブランチ --repo _local/名前
lifemanager issue close 12 --repo _local/名前
```

- GitHub を使わないので、`pull`・`actions`・`release`・`team`・`activity`・`history` と、プッシュ・プルは使えません。ブランチは `work back` で戻ってから `git merge` で取り込みます。
- タスクに URL はないので、使う人には番号で伝えます。

## 日誌

```
lifemanager journal write --repo OWNER/REPO --append --body '今日したこと' --plan 12
```

`--append` を付けないと、今日のノートが書き直されて、前に書いたものが消えます。`--plan` は、明日の予定にするタスクの番号です。

## 長い文の渡し方

本文は UTF-8 のファイルに書いて `--body-file` で渡します。改行や記号がそのまま届きます。

```
lifemanager issue create --repo OWNER/REPO --title '題' --type バグ --body-file body.md --json
lifemanager issue comment 12 --repo OWNER/REPO --body-file comment.md --json
```

- Git Bash では、`/` で始まる値がファイルのパスに変えられます。その値を渡すときは、コマンドの前に `MSYS_NO_PATHCONV=1` を付け、ファイルは `C:/…` の形で書きます。
- Windows PowerShell 5.1 で日本語が文字化けするときは、先に `[Console]::OutputEncoding = [Text.Encoding]::UTF8` を実行します。

## 報告

書き込んだあとは、番号と URL（`--json` の `number` と `url`）を使う人に伝えます。`dropped` に何か入っていたら、その項目は付いていないので、それも伝えます。
