/* Database schema.
 *
 * Follows docs/web/SPEC.md §2.2 (organizations and sharing) and §2.3 (library).
 *
 * Principle: access rights are NOT derived from what the browser sends. Every
 * query for a project goes through `lib/projects.ts`, which checks them
 * against these tables.
 */

import {
  boolean,
  index,
  integer,
  jsonb,
  pgEnum,
  pgTable,
  primaryKey,
  real,
  text,
  timestamp,
  uniqueIndex,
} from 'drizzle-orm/pg-core';
import type { AdapterAccountType } from 'next-auth/adapters';

/* --------------------------------------------------------- accounts (Auth.js) */

export const users = pgTable('user', {
  id: text('id').primaryKey().$defaultFn(() => crypto.randomUUID()),
  name: text('name'),
  email: text('email').unique().notNull(),
  emailVerified: timestamp('emailVerified', { mode: 'date' }),
  image: text('image'),
  createdAt: timestamp('createdAt').defaultNow().notNull(),
});

export const accounts = pgTable(
  'account',
  {
    userId: text('userId')
      .notNull()
      .references(() => users.id, { onDelete: 'cascade' }),
    type: text('type').$type<AdapterAccountType>().notNull(),
    provider: text('provider').notNull(),
    providerAccountId: text('providerAccountId').notNull(),
    refresh_token: text('refresh_token'),
    access_token: text('access_token'),
    expires_at: integer('expires_at'),
    token_type: text('token_type'),
    scope: text('scope'),
    id_token: text('id_token'),
    session_state: text('session_state'),
  },
  (t) => [primaryKey({ columns: [t.provider, t.providerAccountId] })],
);

export const sessions = pgTable('session', {
  sessionToken: text('sessionToken').primaryKey(),
  userId: text('userId')
    .notNull()
    .references(() => users.id, { onDelete: 'cascade' }),
  expires: timestamp('expires', { mode: 'date' }).notNull(),
});

/* ------------------------------------------------------------- organizace */

export const memberRole = pgEnum('member_role', ['owner', 'admin', 'member']);

export const organizations = pgTable(
  'organization',
  {
    id: text('id').primaryKey().$defaultFn(() => crypto.randomUUID()),
    name: text('name').notNull(),
    /**
     * Email domain for automatic assignment. Anyone signing in with an address
     * in it becomes a member — which is why claiming one has to be proved, not
     * merely typed, and why only one organization may hold each.
     */
    emailDomain: text('emailDomain'),
    createdAt: timestamp('createdAt').defaultNow().notNull(),
  },
  // A domain is claimed once. Without this, two organizations could hold the
  // same one and a company's staff would be split between them by nothing
  // more than which row the query returned first.
  (t) => [uniqueIndex('organization_domain_idx').on(t.emailDomain)],
);

export const memberships = pgTable(
  'membership',
  {
    organizationId: text('organizationId')
      .notNull()
      .references(() => organizations.id, { onDelete: 'cascade' }),
    userId: text('userId')
      .notNull()
      .references(() => users.id, { onDelete: 'cascade' }),
    role: memberRole('role').notNull().default('member'),
    createdAt: timestamp('createdAt').defaultNow().notNull(),
    /**
     * When the membership was revoked, if it was.
     *
     * The row stays, rather than being deleted, because of the email-domain
     * rule: it runs on every sign-in, so a hard delete was undone the next
     * morning and the person let go was a member again — with edit rights on
     * every project in the organization, and nobody told. A tombstone here
     * makes the rule's `onConflictDoNothing` hit an existing row and do
     * nothing, which is exactly the intent. An explicit invitation clears it.
     */
    removedAt: timestamp('removedAt'),
  },
  (t) => [
    primaryKey({ columns: [t.organizationId, t.userId] }),
    index('membership_user_idx').on(t.userId),
  ],
);

export const invitations = pgTable(
  'invitation',
  {
    id: text('id').primaryKey().$defaultFn(() => crypto.randomUUID()),
    organizationId: text('organizationId')
      .notNull()
      .references(() => organizations.id, { onDelete: 'cascade' }),
    email: text('email').notNull(),
    role: memberRole('role').notNull().default('member'),
    invitedBy: text('invitedBy')
      .notNull()
      .references(() => users.id, { onDelete: 'cascade' }),
    acceptedAt: timestamp('acceptedAt'),
    createdAt: timestamp('createdAt').defaultNow().notNull(),
  },
  (t) => [uniqueIndex('invitation_org_email_idx').on(t.organizationId, t.email)],
);

/* -------------------------------------------------------------- projects */

export const projects = pgTable(
  'project',
  {
    id: text('id').primaryKey().$defaultFn(() => crypto.randomUUID()),
    name: text('name').notNull(),
    note: text('note').notNull().default(''),
    locationName: text('locationName'),
    lat: real('lat'),
    lon: real('lon'),
    /**
     * Project geometry and parameters. The shape is owned by `@tectora/core`,
     * not by the database — the engine evolves faster than the tables.
     */
    data: jsonb('data').notNull(),
    /** Last computed quantities, so a listing needs no recalculation. */
    result: jsonb('result'),
    /** Owner: either a user's personal project, or an organization's. */
    ownerUserId: text('ownerUserId').references(() => users.id, { onDelete: 'cascade' }),
    organizationId: text('organizationId').references(() => organizations.id, {
      onDelete: 'cascade',
    }),
    createdBy: text('createdBy')
      .notNull()
      .references(() => users.id, { onDelete: 'restrict' }),
    updatedBy: text('updatedBy')
      .notNull()
      .references(() => users.id, { onDelete: 'restrict' }),
    createdAt: timestamp('createdAt').defaultNow().notNull(),
    updatedAt: timestamp('updatedAt').defaultNow().notNull(),
    deletedAt: timestamp('deletedAt'),
  },
  (t) => [
    index('project_owner_idx').on(t.ownerUserId),
    index('project_org_idx').on(t.organizationId),
    index('project_updated_idx').on(t.updatedAt),
  ],
);

export const shareLevel = pgEnum('share_level', ['view', 'edit']);

export const shares = pgTable(
  'share',
  {
    projectId: text('projectId')
      .notNull()
      .references(() => projects.id, { onDelete: 'cascade' }),
    /** Sharing works with an email that has never signed in. */
    email: text('email').notNull(),
    level: shareLevel('level').notNull().default('view'),
    sharedBy: text('sharedBy')
      .notNull()
      .references(() => users.id, { onDelete: 'cascade' }),
    createdAt: timestamp('createdAt').defaultNow().notNull(),
  },
  (t) => [
    primaryKey({ columns: [t.projectId, t.email] }),
    index('share_email_idx').on(t.email),
  ],
);

/* ------------------------------------------------------ audit and versions */

export const projectVersions = pgTable(
  'project_version',
  {
    id: text('id').primaryKey().$defaultFn(() => crypto.randomUUID()),
    projectId: text('projectId')
      .notNull()
      .references(() => projects.id, { onDelete: 'cascade' }),
    data: jsonb('data').notNull(),
    /** Who made the change — feeds the "last changed by" column in the listing. */
    changedBy: text('changedBy')
      .notNull()
      .references(() => users.id, { onDelete: 'restrict' }),
    /** The change may have come from an AI over MCP — so it is clear whose is whose. */
    viaMcp: boolean('viaMcp').notNull().default(false),
    createdAt: timestamp('createdAt').defaultNow().notNull(),
  },
  (t) => [index('version_project_idx').on(t.projectId, t.createdAt)],
);

/* ------------------------------------------------------------- AI access */

/**
 * Tokens for the MCP server. Only a hash is stored — whoever gets into the
 * database still cannot sign in as someone else.
 */
export const apiTokens = pgTable(
  'api_token',
  {
    id: text('id').primaryKey().$defaultFn(() => crypto.randomUUID()),
    userId: text('userId')
      .notNull()
      .references(() => users.id, { onDelete: 'cascade' }),
    /** A user-chosen label, so they can tell which token is which. */
    label: text('label').notNull(),
    /** SHA-256 hash of the token in hex. The user sees the token itself once. */
    tokenHash: text('tokenHash').notNull().unique(),
    /** Last four characters, to recognize it in a listing. */
    hint: text('hint').notNull(),
    lastUsedAt: timestamp('lastUsedAt'),
    revokedAt: timestamp('revokedAt'),
    createdAt: timestamp('createdAt').defaultNow().notNull(),
  },
  (t) => [index('api_token_user_idx').on(t.userId)],
);

export type User = typeof users.$inferSelect;
export type ApiToken = typeof apiTokens.$inferSelect;
export type Organization = typeof organizations.$inferSelect;
export type Membership = typeof memberships.$inferSelect;
export type Project = typeof projects.$inferSelect;
export type Share = typeof shares.$inferSelect;
