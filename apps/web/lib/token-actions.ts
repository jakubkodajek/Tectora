'use server';

import { revalidatePath } from 'next/cache';
import { actor, guard } from './action-guard';
import { createToken, listTokens, revokeToken } from './api-tokens';

export async function createTokenAction(label: string) {
  return guard(async () => {
    const r = await createToken(await actor(), label);
    revalidatePath('/settings');
    return r;
  });
}

export async function listTokensAction() {
  return guard(async () => listTokens(await actor()));
}

export async function revokeTokenAction(id: string) {
  return guard(async () => {
    await revokeToken(await actor(), id);
    revalidatePath('/settings');
  });
}
