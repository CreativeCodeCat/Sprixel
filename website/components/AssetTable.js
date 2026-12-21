import { formatSize } from '../lib/releases';

// A release's files, with what each is for and its size.
export default function AssetTable({ assets }) {
  return (
    <table className="docs-table download-table">
      <thead>
        <tr>
          <th>File</th>
          <th>For</th>
          <th>Size</th>
        </tr>
      </thead>
      <tbody>
        {assets.map((a) => (
          <tr key={a.name}>
            <td>
              <a href={a.url}>{a.name}</a>
            </td>
            <td>{a.label}</td>
            <td>{formatSize(a.size)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
