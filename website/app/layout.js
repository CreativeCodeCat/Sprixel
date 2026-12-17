import './globals.css';
import Header from '../components/Header';
import Footer from '../components/Footer';
import { withBase } from '../lib/site';

export const metadata = {
  title: { default: 'Sprixel', template: '%s · Sprixel' },
  description: 'Sprixel is a free pixel-art and animation editor written in Rust.',
  icons: { icon: withBase('/img/icon-64.png') },
};

export default function RootLayout({ children }) {
  return (
    <html lang="en">
      <body>
        <Header />
        <main>{children}</main>
        <Footer />
      </body>
    </html>
  );
}
