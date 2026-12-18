// Shared entrance choreography; keep React refresh boundaries component-only.
export const rise = {
  hide: { opacity: 0, y: 6 },
  show: { opacity: 1, y: 0, transition: { duration: 0.18 } },
};
