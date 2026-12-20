import { createRoot } from "react-dom/client";
import { MotionConfig } from "motion/react";
import SettingsApp from "./SettingsApp";
import "./settings.css";
import "./studio.css";
import "./gallery.css";

const root = document.getElementById("root");
if (!root) throw new Error("Missing Settings mount point.");
createRoot(root).render(
  <MotionConfig reducedMotion="user">
    <SettingsApp />
  </MotionConfig>,
);
