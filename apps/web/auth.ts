import NextAuth from 'next-auth';
import Google from 'next-auth/providers/google';
import { DrizzleAdapter } from '@auth/drizzle-adapter';
import { getDb, hasDatabase } from '@/db';
import { onFirstSignIn } from '@/lib/organizations';
import { accounts, sessions, users } from '@/db/schema';

/** Is sign-in configured at all? Without a database and keys it is demo only. */
export function authConfigured(): boolean {
  return (
    hasDatabase() &&
    Boolean(process.env.AUTH_GOOGLE_ID) &&
    Boolean(process.env.AUTH_GOOGLE_SECRET)
  );
}

/**
 * Sign-in exclusively through Google (SPEC.md A-1) — no passwords, so there
 * is nothing to steal and nothing to forget.
 */
export const { handlers, auth, signIn, signOut } = NextAuth({
  // The adapter is only passed when there is a database — otherwise Auth.js
  // would throw on module load and the build would not even complete.
  ...(hasDatabase()
    ? {
        adapter: DrizzleAdapter(getDb(), {
          usersTable: users,
          accountsTable: accounts,
          sessionsTable: sessions,
        }),
      }
    : {}),
  providers: [Google],
  /*
   * With sign-in unconfigured no sessions are ever created, so the secret is
   * a formality — but Auth.js always demands one and spews an error into the
   * log without it. The fallback is used ONLY when the backend is not running.
   */
  secret: process.env.AUTH_SECRET ?? (authConfigured() ? undefined : 'tectora-bez-backendu'),
  /*
   * Outside Vercel, Auth.js will not trust the Host header by itself and
   * `auth()` then quietly yields no session — the request looks forged to it.
   * The host is ours in every environment we run in, so say so.
   */
  trustHost: true,
  pages: { signIn: '/login' },
  callbacks: {
    async session({ session, user }) {
      if (session.user) session.user.id = user.id;
      return session;
    },
    async signIn({ user }) {
      // Pending invitations and the email-domain rule, applied at sign-in
      // rather than on the first project — otherwise the invited colleague
      // would see an empty library and not know why. The logic lives in
      // `lib/organizations.ts`, where a test can reach it.
      if (user.email && user.id) await onFirstSignIn(user.id, user.email);
      return true;
    },
  },
});

declare module 'next-auth' {
  interface Session {
    user: {
      id: string;
      name?: string | null;
      email?: string | null;
      image?: string | null;
    };
  }
}
