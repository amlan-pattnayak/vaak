// Tally-styled loading skeleton matching PageHeader + Group + Row anatomy so page switches never flash blank.
export function PageSkeleton({
  title,
  groups = [3, 3],
  stage = false,
}: {
  title?: string;
  groups?: number[];
  stage?: boolean;
}) {
  return (
    <div className="page-skel" aria-busy="true" aria-label="Loading">
      <header className="page-header flex flex-col gap-2 pb-5">
        {title ? (
          <h1 className="page-title">{title}</h1>
        ) : (
          <span className="skel h-[24px] w-[140px]" />
        )}
        <span className="skel h-[14px] w-[320px] max-w-full" />
      </header>
      {stage && <div className="skel mb-6 h-[172px] w-full rounded-[var(--gesso-radius-container)]" />}
      {groups.map((count, gi) => (
        <section key={gi} className="group-block">
          <span className="skel mb-2.5 block h-[12px] w-[96px]" />
          <div className="rows">
            {Array.from({ length: count }, (_, ri) => (
              <div key={ri} className="row-wrap">
                <div className="row">
                  <span className="skel size-[18px] shrink-0 rounded-[4px]" />
                  <span className="flex min-w-0 flex-1 flex-col gap-1.5">
                    <span className="skel h-[14px]" style={{ width: `${120 + ((gi * 37 + ri * 53) % 90)}px` }} />
                    <span className="skel h-[12px]" style={{ width: `${180 + ((gi * 41 + ri * 67) % 140)}px` }} />
                  </span>
                  <span className="skel h-[26px] w-[76px] shrink-0 rounded-[var(--gesso-radius-control)]" />
                </div>
              </div>
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}
