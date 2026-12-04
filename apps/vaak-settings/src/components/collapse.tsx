// Opens and closes a row's body in place: height eases from 0 to its natural size on the window's spring (critically
// damped, so it settles without overshoot, 260 ms), the contents fade and drop 4 px into place. The body stays
// mounted so closing animates too; while closed it is inert (no focus, no screen reader).
export function Collapse({ open, children }: { open: boolean; children: React.ReactNode }) {
  return (
    <div className="vaak-collapse" data-open={open || undefined} inert={!open}>
      <div className="vaak-collapse-inner">{children}</div>
    </div>
  );
}
