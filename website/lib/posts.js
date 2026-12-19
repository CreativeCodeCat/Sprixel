import fs from 'node:fs';
import path from 'node:path';
import matter from 'gray-matter';
import { marked } from 'marked';

const dir = path.join(process.cwd(), 'content', 'posts');
const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

// Every post in content/posts, newest first (ties sorted by time, then title). File names look like
// 2026-12-17-some-title.md; the date comes from the front matter. An optional `time: HH:MM` key
// (24-hour, UTC) adds the time of day to the date shown. Quote it (time: "14:30"): unquoted,
// YAML reads 14:30 as a number.
const TIME = /^([01]\d|2[0-3]):[0-5]\d$/;
export function getPosts() {
  return fs
    .readdirSync(dir)
    .filter((file) => file.endsWith('.md'))
    .map((file) => {
      const { data, content } = matter(fs.readFileSync(path.join(dir, file), 'utf8'));
      const date = new Date(data.date);
      const time = TIME.test(String(data.time ?? '')) ? String(data.time) : null;
      const day = date.toISOString().slice(0, 10);
      return {
        slug: file.replace(/^\d{4}-\d{2}-\d{2}-/, '').replace(/\.md$/, ''),
        title: data.title,
        date: day,
        time,
        dateLabel: `${date.getUTCDate()} ${MONTHS[date.getUTCMonth()]} ${date.getUTCFullYear()}${time ? `, ${time} UTC` : ''}`,
        image: data.image,
        tag: data.tag,
        tagClass: data.tag_class,
        summary: data.summary,
        html: marked.parse(content),
      };
    })
    .sort((a, b) => `${b.date} ${b.time ?? ''}`.localeCompare(`${a.date} ${a.time ?? ''}`) || a.title.localeCompare(b.title));
}

// The same posts without the body, for lists (keeps the page payload small).
export function getPostSummaries() {
  return getPosts().map(({ html, ...post }) => post);
}
