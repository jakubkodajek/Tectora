ALTER TABLE "membership" ADD COLUMN "removedAt" timestamp;--> statement-breakpoint
CREATE UNIQUE INDEX "organization_domain_idx" ON "organization" USING btree ("emailDomain");