import { NOTICE_LABELS, type Notice } from "../../lib/notices";
import { Avatar } from "../common/Avatar";

/** 通知の左: 操作した人の顔と、種類の小さな印。人のいない通知（期限・チェックなど）は、種類の印だけ */
export function NoticeFace({ notice: n }: { notice: Notice }) {
  if (!n.who) return <span className="nt-face-ic" aria-hidden="true">{n.icon}</span>;
  return (
    <span className="nt-face">
      <Avatar login={n.who} url={n.avatar} className="nt-face-img" />
      <span className="nt-face-kind" title={NOTICE_LABELS[n.kind]} aria-hidden="true">{n.icon}</span>
    </span>
  );
}
