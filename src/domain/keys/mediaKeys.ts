import type { Lang } from "@/types";

/** Media keys (an Apple-layout F-row without Fn, volume knobs …): `[ko, en]`. */
const MEDIA_KEY_LABELS: Record<string, [string, string]> = {
  VolumeUp: ["음량 증가", "Volume Up"],
  VolumeDown: ["음량 감소", "Volume Down"],
  Mute: ["음소거", "Mute"],
  BrightnessUp: ["밝기 증가", "Brightness Up"],
  BrightnessDown: ["밝기 감소", "Brightness Down"],
  ContrastUp: ["대비 증가", "Contrast Up"],
  ContrastDown: ["대비 감소", "Contrast Down"],
  KeyboardLightUp: ["키보드 조명 증가", "Keyboard Light Up"],
  KeyboardLightDown: ["키보드 조명 감소", "Keyboard Light Down"],
  KeyboardLightToggle: ["키보드 조명 전환", "Keyboard Light Toggle"],
  PlayPause: ["재생/일시정지", "Play/Pause"],
  NextTrack: ["다음 트랙", "Next Track"],
  PreviousTrack: ["이전 트랙", "Previous Track"],
  FastForward: ["빨리 감기", "Fast Forward"],
  Rewind: ["되감기", "Rewind"],
  LaunchPanel: ["Launchpad", "Launchpad"],
  Launchpad: ["Launchpad", "Launchpad"],
  MissionControl: ["Mission Control", "Mission Control"],
  Eject: ["꺼내기", "Eject"],
  VideoMirror: ["화면 미러링", "Video Mirror"],
  CapsLock: ["Caps Lock", "Caps Lock"],
  Power: ["전원", "Power"],
  Help: ["도움말", "Help"],
  NumLock: ["Num Lock", "Num Lock"],
};

export const mediaKeyLabel = (token: string, lang: Lang): string | null => {
  const label = MEDIA_KEY_LABELS[token];
  if (label === undefined) {
    return null;
  }
  return lang === "ko" ? label[0] : label[1];
};
