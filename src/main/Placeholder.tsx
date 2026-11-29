import { PageDef } from "./pages";

export function Placeholder({ page }: { page: PageDef }) {
  return (
    <div className="ph">
      <div className="orb"><page.icon /></div>
      <h4>{page.label}</h4>
      <p>{page.desc}</p>
      {page.milestone && <span className="tag">将在 {page.milestone} 实现</span>}
    </div>
  );
}
