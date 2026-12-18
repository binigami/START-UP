import { useLayoutEffect, useRef } from "react";
import type { Accent, DockSkin, PetBehavior, PetType } from "../types";
import { colors } from "../types";

type PetOptions = {
  type: PetType;
  behavior: PetBehavior;
  quiet: boolean;
  active: boolean;
  travel: boolean;
};
type SkinOptions = {
  skin: DockSkin;
  petType: PetType;
  behavior: PetBehavior;
  paused: boolean;
  active: boolean;
  accent: string;
};
type Renderer<T> = {
  update: (options: Partial<T>) => void;
  destroy: () => void;
};
declare global {
  interface Window {
    NotchPets: {
      mount: (
        element: HTMLElement,
        options: PetOptions,
      ) => Renderer<PetOptions>;
    };
    DockSkins: { mount: (element: HTMLElement) => Renderer<SkinOptions> };
  }
}

// The live shells use these exact same local renderers. Keep one instance per
// host, updating in place so React renders do not restart an animation loop.
export function PetArt({
  type,
  behavior,
  quiet = false,
  active = true,
  travel = false,
  className = "",
  accent,
}: {
  type: PetType;
  behavior: PetBehavior;
  quiet?: boolean;
  active?: boolean;
  travel?: boolean;
  className?: string;
  accent?: Accent;
}) {
  const host = useRef<HTMLSpanElement>(null);
  const renderer = useRef<Renderer<PetOptions> | null>(null);
  const initial = useRef({ type, behavior, quiet, active, travel });
  useLayoutEffect(() => {
    if (!host.current) return;
    const instance = window.NotchPets.mount(host.current, initial.current);
    renderer.current = instance;
    return () => {
      renderer.current = null;
      instance.destroy();
    };
  }, []);
  useLayoutEffect(() => {
    renderer.current?.update({ type, behavior, quiet, active, travel });
  }, [type, behavior, quiet, active, travel]);
  return (
    <span
      data-accent={accent}
      aria-hidden="true"
      className={"s8-pet-host " + className}
      ref={host}
    />
  );
}
export function SkinArt({
  skin,
  petType,
  behavior,
  accent,
  quiet = false,
  active = true,
}: {
  skin: DockSkin;
  petType: PetType;
  behavior: PetBehavior;
  accent: Accent;
  quiet?: boolean;
  active?: boolean;
}) {
  const host = useRef<HTMLSpanElement>(null),
    renderer = useRef<Renderer<SkinOptions> | null>(null);
  useLayoutEffect(() => {
    if (!host.current) return;
    const instance = window.DockSkins.mount(host.current);
    renderer.current = instance;
    return () => {
      renderer.current = null;
      instance.destroy();
    };
  }, []);
  useLayoutEffect(() => {
    renderer.current?.update({
      skin,
      petType,
      behavior,
      accent: colors[accent],
      paused: quiet,
      active,
    });
  }, [skin, petType, behavior, accent, quiet, active]);
  return <span ref={host} aria-hidden="true" className="s8-skin-host" />;
}
