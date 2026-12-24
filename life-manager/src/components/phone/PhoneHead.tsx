// スマホの上の段: 画面の名前と、リポジトリの名前（見るだけ。切り替えはメニューの「リポジトリ」）
import { isLocalProject } from "../../lib/project";

export function PhoneHead({ title, owner, name }: { title: string; owner: string; name: string }) {
  return (
    <header className="phone-head">
      <h1>{title}</h1>
      <span className="phone-head-repo">
        <span aria-hidden="true">{isLocalProject(owner) ? "📁" : "📦"}</span> {name}
      </span>
    </header>
  );
}
