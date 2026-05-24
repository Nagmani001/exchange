import { Router, Request, Response } from "express";
import { RedisManager } from "../redisManager";
import {
  CREATE_ORDER,
  CANCEL_ORDER,
  GET_OPEN_ORDERS,
} from "@repo/common/consts";

export const orderRouter: Router = Router();

orderRouter.post("/", async (req: Request, res: Response) => {
  const { market, price, quantity, side, userId } = req.body;

  if (!market || !price || !quantity || !side || !userId) {
    return res
      .status(400)
      .json({
        message: "market, price, quantity, side, and userId are required",
      });
  }

  if (side !== "buy" && side !== "sell") {
    return res.status(400).json({ message: "side must be buy or sell" });
  }

  const response = await RedisManager.getInstance().sendAndAwait({
    type: CREATE_ORDER,
    data: { market, price, quantity, side, userId },
  });

  if (response.type !== "ORDER_PLACED") {
    const error =
      response.type === "ORDER_CANCELLED" ? response.payload.error : undefined;
    return res.status(400).json({
      message: error ?? "Order rejected. Check your balance and try again.",
    });
  }

  res.json(response.payload);
});

orderRouter.delete("/", async (req: Request, res: Response) => {
  const { orderId, market } = req.body;
  const response = await RedisManager.getInstance().sendAndAwait({
    type: CANCEL_ORDER,
    data: { orderId, market },
  });
  res.json(response.payload);
});

orderRouter.get("/open", async (req: Request, res: Response) => {
  const response = await RedisManager.getInstance().sendAndAwait({
    type: GET_OPEN_ORDERS,
    data: {
      userId: req.query.userId as string,
      market: req.query.market as string,
    },
  });
  res.json(response.payload);
});
