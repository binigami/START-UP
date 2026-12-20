import { useId, useState, type ReactNode } from "react";
import { AnimatePresence, motion } from "motion/react";
import { GlassButton, useQuiet } from "./Glass";
import { Icon } from "./Icon";

/** Keep keyboard traversal out of collapsed content; spring the actual height. */
export function Accordion({title, detail, children, initial = false, onToggle}:{
  title: string; detail?: string; children: ReactNode; initial?: boolean; onToggle?:(open:boolean)=>void;
}) {
  const [open, setOpen] = useState(initial), id = useId(), quiet = useQuiet();
  return <section className="s9-fold">
    <GlassButton className="s9-fold-head" aria-expanded={open} aria-controls={id} onClick={() => {setOpen(!open);onToggle?.(!open)}}>
      <span><b>{title}</b>{detail && <small>{detail}</small>}</span>
      <motion.i animate={{rotate:open ? 90 : 0}} transition={quiet?{duration:0}:{type:"spring",stiffness:370,damping:30}}><Icon name="chevron" size={14}/></motion.i>
    </GlassButton>
    <AnimatePresence initial={false}>{open && <motion.div id={id} className="s9-fold-clip" initial={{height:0,opacity:0}} animate={{height:"auto",opacity:1}} exit={{height:0,opacity:0}} transition={quiet?{duration:0}:{type:"spring",stiffness:330,damping:33}}>
      <div className="s9-fold-body">{children}</div>
    </motion.div>}</AnimatePresence>
  </section>;
}
