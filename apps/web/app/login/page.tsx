import { authConfigured, signIn } from '@/auth';
import { LoginView } from './view';

export const metadata = { title: 'Přihlášení — Tectora' };

export default function LoginPage() {
  return (
    <LoginView
      configured={authConfigured()}
      signIn={async () => {
        'use server';
        await signIn('google', { redirectTo: '/' });
      }}
    />
  );
}
