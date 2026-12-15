---
name: pyside6-notch-craft
description: Native Windows 11 Dynamic Island / NotchPixel UI craft for PySide6. Use whenever redesigning, styling, or polishing frontend widgets, icons, spacing, typography, or animations.
---

# PySide6 Native Notch UI Craft Rules

1. **Ban "Vibecoded" ASCII/Unicode Icons:** Never use raw text characters like `↓`, `↑`, `<`, `>`, `×`, or emoji as button labels. Render crisp `1.5px`-stroke vector icons via `QPainter` (`QPainter.Antialiasing`) or `QIcon` inside `frontend/icons.py`.
2. **Strict 8px Spatial Grid & Unified Control Heights:**
   - Outer notch padding: `14px` horizontal, `12px` vertical.
   - Standard action pill height: `30px` (`border-radius: 15px`); compact icon button: `28x28px` (`border-radius: 14px`); thumbnail tile: `76x88px` (`border-radius: 12px`).
   - Minimum `8px` gap between every sibling widget—never let borders touch or text truncate awkwardly.
3. **Layered Obsidian Glass Palette (Windows 11 Mica/Acrylic Feel):**
   - Base notch surface: `#0E1117` (94% alpha) with a `1px` top/outer specular rim (`rgba(255, 255, 255, 28)`) and subtle inner elevation card (`#161B24`, border `rgba(255, 255, 255, 18)`).
   - Single restrained accent: Electric Sky `#38BDF8` for active states/progress; Soft Emerald `#34D399` only for verified completion; Rose `#FB7185` only for destructive/error states.
4. **Typography Hierarchy (`Segoe UI Variable` / `Segoe UI`):**
   - Header title: `13px` SemiBold `#F8FAFC`.
   - Primary item title: `12px` Medium `#E2E8F0`.
   - Metadata / file sizes / subtitles: `11px` Regular `#94A3B8`.
5. **Progressive Disclosure & Calm Motion:**
   - Never crowd more than 4–5 controls in one horizontal row.
   - Keep `OutCubic` geometry/opacity transitions snappy (`160ms–220ms`) and stop all timers/animations immediately at rest (`0.0%` idle CPU).
