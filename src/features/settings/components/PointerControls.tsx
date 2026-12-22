import { Accordion } from "./Accordion";
import { Palette, PetPicker, PetBehaviors, SkinPicker } from "./PickerGrids";
import { AnimatePresence, motion } from "motion/react";
import {
  type Settings,
  type Patch,
  type Display,
  type Action,
  modes,
} from "../types";
import {
  SpotlightCard,
  GlassToggle,
  SegmentedPill,
  PrecisionSlider,
  GlassButton,
  ToolButton,
} from "./Glass";
const toOptions = <T extends string>(
  pairs: ReadonlyArray<readonly [T, string]>,
) => pairs.map(([id, label]) => ({ id, label }));
export interface ControlProps {
  s: Settings;
  change: Patch;
  action: (a: Action) => void;
  monitors: Display[];
}
export function PointerControls({ s, change, action, monitors }: ControlProps) {
  const island = s.bar_shape === "island",
    custom = island && s.bar_position === "custom";
  const monitorsList = [
    { id: "primary", label: "Primary display" },
    ...monitors
      .filter((m) => m.id !== "primary")
      .map((m) => ({
        id: m.id,
        label: m.label + " · " + m.width + "×" + m.height,
      })),
  ];
  if (!monitorsList.some((m) => m.id === s.bar_monitor))
    monitorsList.push({
      id: s.bar_monitor,
      label: "Previously selected display (offline)",
    });
  return (
    <>
      <SpotlightCard
        index="01 / PLACEMENT"
        icon="bar"
        title="Form & placement"
        hint="One bar, two silhouettes. Choose where it lives."
      >
        <GlassToggle
          label="Enable Notch / Island"
          hint="Show the bar independently of the Floating Dock."
          on={s.bar_enabled}
          change={(b) => change({ bar_enabled: b })}
        />
        <SegmentedPill
          label="Bar form"
          kind="cards"
          options={toOptions([
            ["notch", "Notch"],
            ["island", "Island"],
          ] as const).map((o, i) => ({
            ...o,
            icon: i ? "layers" : "bar",
            hint: i ? "Detached, rounded glass" : "Flush with the top edge",
          }))}
          value={s.bar_shape}
          change={(v) =>
            change(
              v === "notch" && s.bar_position === "custom"
                ? { bar_shape: v, bar_position: "center" }
                : { bar_shape: v },
            )
          }
        />
        <Accordion title="Display & alignment" detail="Monitor, edge placement and position reset">
        <SegmentedPill
          label="Monitor"
          options={monitorsList}
          value={s.bar_monitor}
          change={(v) => change({ bar_monitor: v })}
        />
        <SegmentedPill
          label="Bar position"
          options={toOptions(
            island
              ? [
                  ["left", "Left"],
                  ["center", "Center"],
                  ["right", "Right"],
                  ["custom", "Custom"],
                ]
              : [
                  ["left", "Left"],
                  ["center", "Center"],
                  ["right", "Right"],
                ],
          )}
          value={s.bar_position}
          change={(v) =>
            change({ bar_position: v as Settings["bar_position"] })
          }
        />
        {(s.bar_position === "left" || s.bar_position === "right") && (
          <PrecisionSlider
            label="Edge margin"
            value={s.bar_edge_margin_px}
            min={0}
            max={64}
            unit=" px"
            change={(v) => change({ bar_edge_margin_px: v }, true)}
          />
        )}
        {island && !custom && (
          <PrecisionSlider
            label="Island top gap"
            value={s.island_top_offset_px}
            min={0}
            max={24}
            unit=" px"
            change={(v) => change({ island_top_offset_px: v }, true)}
          />
        )}
        {custom && (
          <p className="inline-tip">
            Drag the Island on the desktop or in the preview to set its
            position.
          </p>
        )}
        <ToolButton icon="reset" onClick={() => action("reset_bar_position")}>
          Reset Bar Position
        </ToolButton>
        </Accordion>
      </SpotlightCard>
      <SpotlightCard
        index="02 / MATERIAL"
        icon="appearance"
        title="Resting look & theme"
        hint="Shape the quiet moments between interactions."
      >
        <SegmentedPill
          label="When resting, show"
          options={toOptions([
            ["pet", "A pet"],
            ["clock", "Time"],
            ["date", "Date"],
            ["dot", "Minimal dot"],
            ["stealth", "Nothing, just the bar"],
          ] as const)}
          value={s.resting_content}
          change={(v) => change({ resting_content: v })}
        />
        <AnimatePresence initial={false}>
          {s.resting_content === "pet" && (
            <motion.div
              key="resting-pet"
              className="s8-reveal"
              initial={{ opacity: 0, y: 3 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0 }}
            >
              <PetPicker s={s} change={change} />
              <PetBehaviors s={s} change={change} />
            </motion.div>
          )}
        </AnimatePresence>
        <Accordion title="Silhouette tuning" detail="Scale and corner roundness">
        <div className="v-grid">
          <PrecisionSlider
            label="Resting scale"
            value={s.resting_scale_pct}
            min={80}
            max={130}
            unit="%"
            change={(v) => change({ resting_scale_pct: v }, true)}
          />
          <PrecisionSlider
            label="Open scale"
            value={s.open_scale_pct}
            min={85}
            max={130}
            unit="%"
            change={(v) => change({ open_scale_pct: v }, true)}
          />
        </div>
        <SegmentedPill
          label="Corner roundness"
          options={toOptions([
            ["soft", "Soft"],
            ["balanced", "Balanced"],
            ["pill", "Pill"],
          ] as const)}
          value={s.corner_roundness}
          change={(v) => change({ corner_roundness: v })}
        />
        </Accordion>
        <Palette s={s} change={change} action={action} />
        <PrecisionSlider
          label="Rim intensity"
          value={s.rim_intensity_pct}
          min={0}
          max={100}
          unit="%"
          change={(v) => change({ rim_intensity_pct: v }, true)}
        />
      </SpotlightCard>
      <SpotlightCard
        index="03 / POINTER"
        icon="pointer"
        title="Hover & click-through"
        hint="Decide what receives a click and when the bar unfolds."
      >
        <PrecisionSlider
          label="Hover-expand delay"
          min={0}
          max={2000}
          value={s.hover_expand_delay_ms}
          unit=" ms"
          ticks={[0, 500, 1000, 1500, 2000]}
          change={(v) => change({ hover_expand_delay_ms: v }, true)}
        />
        <div className="v-presets" aria-label="Delay presets">
          {[
            ["Instant", 0],
            ["Snappy", 150],
            ["Calm", 400],
            ["Deliberate", 800],
          ].map(([name, v]) => (
            <GlassButton
              key={v}
              aria-pressed={s.hover_expand_delay_ms === v}
              onClick={() => change({ hover_expand_delay_ms: Number(v) })}
            >
              {name} <small>· {v} ms</small>
            </GlassButton>
          ))}
        </div>
        <SegmentedPill
          kind="cards"
          label="Collapsed behavior"
          options={modes.map((m) => ({
            id: m.id,
            label: m.title,
            hint: m.hint,
            icon: m.icon,
          }))}
          value={s.collapsed_click_through}
          change={(v) =>
            change(
              v === "passthrough_hover" && s.bar_open_trigger === "click"
                ? { collapsed_click_through: v, bar_open_trigger: "both" }
                : { collapsed_click_through: v },
            )
          }
        />
        <PrecisionSlider
          label="Auto-collapse delay"
          min={0}
          max={5000}
          value={s.auto_collapse_delay_ms}
          unit=" ms"
          change={(v) => change({ auto_collapse_delay_ms: v }, true)}
        />
        <GlassToggle
          label="Hidden until hover"
          hint="Show a two-pixel strip. Hover within the invisible 18 px band to reveal."
          on={s.hidden_until_hover}
          change={(b) => change({ hidden_until_hover: b })}
        />
        <GlassToggle
          label="Slim on maximized windows"
          hint="Use less space over a maximized foreground app."
          on={s.slim_on_maximized}
          change={(b) => change({ slim_on_maximized: b })}
        />
      </SpotlightCard>

    </>
  );
}
export function MotionControls({s,change}:Pick<ControlProps,"s"|"change">){
  return (
      <SpotlightCard
        index="04 / ENERGY"
        icon="power"
        title="Motion & power"
        hint="Shared by the bar, Dock and Settings."
      >
        <SegmentedPill
          label="Animation speed"
          options={toOptions([
            ["relaxed", "Relaxed"],
            ["normal", "Normal"],
            ["quick", "Quick"],
          ] as const)}
          value={s.animation_speed}
          change={(v) => change({ animation_speed: v })}
        />
        <SegmentedPill
          label="Motion profile"
          options={toOptions([
            ["fluid", "Fluid"],
            ["balanced", "Balanced"],
            ["battery", "Battery"],
          ] as const)}
          value={s.motion_profile}
          change={(v) => change({ motion_profile: v })}
        />
        <SegmentedPill
          label="Reduce motion"
          options={toOptions([
            ["system", "Follow system"],
            ["off", "Off"],
            ["on", "On"],
          ] as const)}
          value={s.reduce_motion_mode}
          change={(v) => change({ reduce_motion_mode: v })}
        />
      </SpotlightCard>
  );
}
export function DockControls({ s, change, action, openWheel }: ControlProps & {openWheel:()=>void}) {
  return (
    <>
      <SpotlightCard
        index="01 / SURFACE"
        icon="orbit"
        title="Floating Dock"
        hint={
          s.dock_enabled
            ? s.bar_enabled
              ? "Paired with " + (s.bar_shape === "notch" ? "Notch" : "Island")
              : "Dock Only"
            : "Independent shell · currently off"
        }
      >
        <GlassToggle
          label="Enable Floating Dock"
          hint="Keep an orb on your desktop, with or without the bar."
          on={s.dock_enabled}
          change={(b) => change({ dock_enabled: b })}
        />
        <div className="v-tools">
          <ToolButton
            disabled={!s.dock_enabled}
            icon="ping"
            onClick={() => action("pulse_dock_preview")}
          >
            Locate / Ping Dock
          </ToolButton>
          <ToolButton
            icon="reset"
            onClick={() => action("reset_dock_position")}
          >
            Reset Dock Position
          </ToolButton>
        </div>
      </SpotlightCard>
      <SpotlightCard
        index="02 / FEEL"
        title="Orb & interactions"
        hint="Fine-tune the glass surface and its response."
        icon="pointer"
      >
        <SkinPicker s={s} change={change} />
        <AnimatePresence initial={false}>
          {s.dock_skin === "pet" && (
            <motion.div
              key="dock-pet-config"
              className="s8-reveal"
              initial={{ opacity: 0, y: 3 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0 }}
            >
              <GlassToggle
                label="Match Bar Pet"
                hint={
                  s.dock_pet_follows_bar
                    ? "Shares the bar’s companion and behavior."
                    : "Choose a separate companion. Behavior still follows the bar."
                }
                on={s.dock_pet_follows_bar}
                change={(v) => change({ dock_pet_follows_bar: v })}
              />
              {!s.dock_pet_follows_bar && (
                <PetPicker s={s} change={change} dock />
              )}
            </motion.div>
          )}
        </AnimatePresence>
        <Accordion title="Orb tuning" detail="Size, opacity, magnetic edges and breathing">
        <PrecisionSlider
          label="Orb Size"
          min={44}
          max={68}
          unit=" px"
          value={s.dock_orb_size_px}
          change={(v) => change({ dock_orb_size_px: v }, true)}
        />
        <div className="v-grid">
          <PrecisionSlider
            label="Idle Opacity"
            min={40}
            max={100}
            unit="%"
            value={s.dock_idle_opacity_pct}
            change={(v) => change({ dock_idle_opacity_pct: v }, true)}
          />
          <PrecisionSlider
            label="Hover Pop Scale"
            min={100}
            max={115}
            value={s.dock_hover_scale_pct}
            format={(n) => (n / 100).toFixed(2) + "×"}
            change={(v) => change({ dock_hover_scale_pct: v }, true)}
          />
        </div>
        <GlassToggle
          label="Snap Orb to Screen Edges"
          hint="On release, glide to the nearest work-area edge."
          on={s.dock_snap_edges}
          change={(b) => change({ dock_snap_edges: b })}
        />
        <GlassToggle
          label="Idle Breathing Aura"
          hint="Pulse the core gently when motion is enabled."
          on={s.dock_idle_pulse}
          change={(b) => change({ dock_idle_pulse: b })}
        />
        </Accordion>
      </SpotlightCard>
      <SpotlightCard
        index="03 / FINISH"
        title="Theme & accent"
        hint="Reflect the bar's finish or light the orb independently."
        icon="appearance"
      >
        <GlassToggle
          label="Match Notch / Island Theme"
          hint={
            s.dock_match_bar_theme
              ? "Follows the bar’s glass and accent."
              : "Uses the independent palette below."
          }
          on={s.dock_match_bar_theme}
          change={(b) => change({ dock_match_bar_theme: b })}
        />
        <AnimatePresence initial={false}>
          {!s.dock_match_bar_theme && (
            <motion.div
              key="dock-theme"
              className="v-reveal"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
            >
              <Palette s={s} change={change} action={action} dock />
            </motion.div>
          )}
        </AnimatePresence>
      </SpotlightCard>
      <article className="v-teaser">
        <div className="teaser-rings" aria-hidden="true">
          <i />
          <i />
          <i />
        </div>
        <span className="eyebrow">INTERACTION / 04</span>
        <h2>Radial wheel</h2>
        <p>
          Arrange the wedges, set the dead zone and choose how the ring opens. Non-system actions are placeholders.
        </p>
        <ToolButton icon="arrow" onClick={openWheel}>Customize radial wheel</ToolButton>
      </article>
    </>
  );
}
