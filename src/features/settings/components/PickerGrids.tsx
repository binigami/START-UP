import { SurfaceOptions } from "./SurfaceOptions";
import type { Settings, Patch, Action } from "../types";
import {
  surfaces,
  accentNames,
  colors,
  pets,
  behaviors,
  skins,
} from "../types";
import { SegmentedPill, useQuiet } from "./Glass";
import { PetArt, SkinArt } from "./SurfaceArt";

type Props = { s: Settings; change: Patch; dock?: boolean };
const options = <T extends string>(items: Record<T, string>) =>
  (Object.keys(items) as T[]).map((id) => ({ id, label: items[id] }));

export function Palette({
  s,
  change,
  action,
  dock = false,
}: Props & { action: (a: Action) => void }) {
  const accent = dock ? s.dock_accent_color : s.accent_color;
  return (
    <>
      <SegmentedPill
        kind="surface-grid"
        label={dock ? "Dock Glass Theme" : "Glass theme / Surface"}
        options={options(surfaces).map((o) => ({
          ...o,
          art: (
            <span
              aria-hidden="true"
              className="s8-material s8-surface"
              data-surface={o.id}
              data-accent={accent}
            />
          ),
        }))}
        value={dock ? s.dock_glass_theme : s.glass_theme}
        change={(v) =>
          change(dock ? { dock_glass_theme: v } : { glass_theme: v })
        }
      />
      <SurfaceOptions s={s} dock={dock} action={action} />
      <SegmentedPill
        kind="accent-grid"
        label={dock ? "Dock Accent Glow" : "Accent glow"}
        options={options(accentNames).map((o) => ({
          ...o,
          color: colors[o.id],
        }))}
        value={accent}
        change={(v) =>
          change(dock ? { dock_accent_color: v } : { accent_color: v })
        }
      />
    </>
  );
}

export function PetPicker({ s, change, dock = false }: Props) {
  const quiet = useQuiet();
  return (
    <SegmentedPill
      kind="pet-grid"
      label={dock ? "Dock pet" : "Pet picker"}
      options={options(pets).map((o) => ({
        ...o,
        art: (
          <PetArt
            type={o.id}
            accent={
              dock && !s.dock_match_bar_theme
                ? s.dock_accent_color
                : s.accent_color
            }
            behavior="sit"
            quiet={quiet}
            className="picker-pet"
          />
        ),
      }))}
      value={dock ? s.dock_pet_type : s.pet_type}
      change={(v) => change(dock ? { dock_pet_type: v } : { pet_type: v })}
    />
  );
}

export function PetBehaviors({ s, change }: Props) {
  return (
    <SegmentedPill
      label="Behavior mode"
      options={options(behaviors)}
      value={s.pet_behavior}
      change={(v) => change({ pet_behavior: v })}
    />
  );
}

export function SkinPicker({ s, change }: Props) {
  const quiet = useQuiet();
  const accent = s.dock_match_bar_theme ? s.accent_color : s.dock_accent_color;
  const theme = s.dock_match_bar_theme ? s.glass_theme : s.dock_glass_theme;
  const optionsWithArt = options(skins).map((o) => ({
    ...o,
    art: (
      <span
        className="s8-skin-sample s8-surface"
        aria-hidden="true"
        data-surface={theme}
        data-accent={accent}
      >
        <SkinArt
          skin={o.id}
          petType={s.dock_pet_follows_bar ? s.pet_type : s.dock_pet_type}
          behavior={s.pet_behavior}
          accent={accent}
          quiet={quiet}
        />
      </span>
    ),
  }));
  return (
    <SegmentedPill
      label="Dock Skin"
      kind="skin-grid"
      options={optionsWithArt}
      value={s.dock_skin}
      change={(v) => change({ dock_skin: v })}
    />
  );
}
