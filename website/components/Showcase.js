import { withBase } from '../lib/site';

// One feature per row: a screenshot beside its description. Rows alternate
// sides down the page.
export default function Showcase({ items }) {
  return (
    <div className="showcase">
      {items.map((item, i) => (
        <section className={`showcase-row${i % 2 ? ' reverse' : ''}`} key={item.title}>
          <figure>
            <img src={withBase(item.image)} width={1280} height={880} alt={item.alt} />
          </figure>
          <div>
            <h3>{item.title}</h3>
            <p>{item.text}</p>
            <ul>
              {item.points.map((point) => (
                <li key={point}>{point}</li>
              ))}
            </ul>
          </div>
        </section>
      ))}
    </div>
  );
}
