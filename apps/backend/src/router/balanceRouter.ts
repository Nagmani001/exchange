import { Router, Request, Response } from "express";
import { GET_BALANCES } from "@repo/common/consts";
import { SUPPORTED_BALANCE_ASSETS } from "@repo/common/assets";
import { RedisManager } from "../redisManager";
import { claimBalanceForUser } from "../lib/grantSignupBalance";

export const balanceRouter: Router = Router();

balanceRouter.get("/", async (req: Request, res: Response) => {
  const response = await RedisManager.getInstance().sendAndAwait({
    type: GET_BALANCES,
    data: { userId: req.userId! },
  });
  res.json(response.payload);
});

balanceRouter.get("/assets", (_req: Request, res: Response) => {
  res.json({ assets: SUPPORTED_BALANCE_ASSETS });
});

balanceRouter.post("/claim", async (req: Request, res: Response) => {
  const { asset, amount } = req.body as { asset?: string; amount?: number };

  if (!asset || typeof amount !== "number" || amount <= 0) {
    return res
      .status(400)
      .json({ message: "asset and positive amount required" });
  }

  if (!(SUPPORTED_BALANCE_ASSETS as readonly string[]).includes(asset)) {
    return res.status(400).json({ message: "Unsupported asset" });
  }

  const response = await claimBalanceForUser(req.userId!, asset, amount);
  res.json(response.payload);
});
