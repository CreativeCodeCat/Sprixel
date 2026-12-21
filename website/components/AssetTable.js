import { formatSize } from '../lib/releases';

// A release's files: the name, what each is for, its size, and a button to download it.
export default function AssetTable({ assets }) {
  return (
    <table className="docs-table download-table">
      <thead>
        <tr>
          <th>File</th>
          <th>For</th>
          <th>Size</th>
          <th aria-label="Download" />
        </tr>
      </thead>
      <tbody>
        {assets.map((a) => (
          <tr key={a.name}>
            <td className="file-name">{a.name}</td>
            <td>
              <span className="platform">{a.label}</span>
            </td>
            <td>{formatSize(a.size)}</td>
            <td>
              <a className="button small" href={a.url}>
                Download
              </a>
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
