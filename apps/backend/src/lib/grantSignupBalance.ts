import { randomUUID } from "crypto";
import { CLAIM_BALANCE } from "@repo/common/consts";
import { SIGNUP_BONUS_USDC } from "@repo/common/assets";
import { RedisManager } from "../redisManager";

export async function grantSignupBalance(userId: string) {
  await RedisManager.getInstance().sendAndAwait({
    type: CLAIM_BALANCE,
    data: {
      userId,
      asset: "USDC",
      amount: String(SIGNUP_BONUS_USDC),
      txnId: `signup-${userId}`,
    },
  });
}

export async function claimBalanceForUser(
  userId: string,
  asset: string,
  amount: number,
) {
  return RedisManager.getInstance().sendAndAwait({
    type: CLAIM_BALANCE,
    data: {
      userId,
      asset,
      amount: String(amount),
      txnId: randomUUID(),
    },
  });
}
