/** 地の色（16 進 6 桁。# なし）の上で読みやすい字の色。濃い色には白、明るい色には黒 */
export function labelInk(color: string): "#000" | "#fff" {
  const channel = (at: number) => {
    const v = parseInt(color.slice(at, at + 2), 16) / 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  const light = 0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4);
  // 中くらいの明るさの緑や青は、黒と白のコントラストがほぼ同じになる。白が読めるうち（4 以上）は白にする
  return 1.05 / (light + 0.05) >= 4 ? "#fff" : "#000";
}
