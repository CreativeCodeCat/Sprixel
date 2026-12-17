import BlogList from '../../components/BlogList';
import { getPostSummaries } from '../../lib/posts';

export const metadata = { title: 'Blog' };

export default function BlogIndex() {
  return <BlogList posts={getPostSummaries()} />;
}
