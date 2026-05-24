import { BASE_CURRENCY } from "@repo/common/consts";
import type { BalanceEntry } from "./httpClient";
import type { Depth } from "./types";

export type OrderSide = "buy" | "sell";
export type OrderType = "limit" | "market";

export type OrderFill = {
  price: string;
  qty: number;
  tradeId: number;
};

export type OrderPlacedResult = {
  orderId: string;
  executedQty: number;
  fills: OrderFill[];
};

export function parseMarket(market: string) {
  const parts = market.split("_");
  const baseAsset = parts[0] ?? "";
  const quoteAsset = parts[1] ?? BASE_CURRENCY;
  return { baseAsset, quoteAsset };
}

export function fmtOrderPrice(price: number) {
  return price.toFixed(2);
}

export function fmtOrderQty(qty: number) {
  return qty.toFixed(3);
}

export function getAvailable(balances: BalanceEntry[], asset: string): number {
  const row = balances.find((b) => b.asset === asset);
  return Number(row?.available ?? 0);
}

export function bestPrices(depth: Depth) {
  let bestBid = 0;
  let bestAsk = Number.POSITIVE_INFINITY;

  for (const [p] of depth.bids) {
    const n = Number(p);
    if (Number.isFinite(n) && n > bestBid) bestBid = n;
  }
  for (const [p] of depth.asks) {
    const n = Number(p);
    if (Number.isFinite(n) && n < bestAsk) bestAsk = n;
  }

  return { bestBid, bestAsk };
}

export function resolveMarketOrderPrice(
  side: OrderSide,
  depth: Depth,
  lastPrice?: string | null,
): number {
  const { bestBid, bestAsk } = bestPrices(depth);

  if (side === "buy") {
    if (bestAsk !== Number.POSITIVE_INFINITY && bestAsk > 0) {
      return bestAsk * 1.001;
    }
    const last = Number(lastPrice);
    if (Number.isFinite(last) && last > 0) return last * 1.001;
    throw new Error("No asks available to execute a market buy");
  }

  if (bestBid > 0) {
    return bestBid * 0.999;
  }
  const last = Number(lastPrice);
  if (Number.isFinite(last) && last > 0) return last * 0.999;
  throw new Error("No bids available to execute a market sell");
}

export function validateOrderInput(params: {
  side: OrderSide;
  type: OrderType;
  price: string;
  quantity: string;
  balances: BalanceEntry[];
  market: string;
  executionPrice?: number;
}): string | null {
  const { baseAsset, quoteAsset } = parseMarket(params.market);
  const qty = Number(params.quantity);

  if (!Number.isFinite(qty) || qty <= 0) {
    return "Enter a valid quantity greater than zero";
  }

  let price = Number(params.price);
  if (params.type === "limit") {
    if (!Number.isFinite(price) || price <= 0) {
      return "Enter a valid limit price greater than zero";
    }
  } else if (params.executionPrice !== undefined) {
    price = params.executionPrice;
  } else {
    return "Could not determine a market price";
  }

  const quoteAvailable = getAvailable(params.balances, quoteAsset);
  const baseAvailable = getAvailable(params.balances, baseAsset);

  if (params.side === "buy") {
    const requiredQuote = qty * price;
    if (quoteAvailable < requiredQuote) {
      return `Insufficient ${quoteAsset}: need ${requiredQuote.toFixed(2)}, available ${quoteAvailable.toFixed(2)}`;
    }
  } else if (baseAvailable < qty) {
    return `Insufficient ${baseAsset}: need ${fmtOrderQty(qty)}, available ${fmtOrderQty(baseAvailable)}`;
  }

  return null;
}

export function describeOrderResult(params: {
  side: OrderSide;
  type: OrderType;
  market: string;
  requestedQty: number;
  result: OrderPlacedResult;
}): string {
  const { baseAsset } = parseMarket(params.market);
  const { executedQty, fills, orderId } = params.result;
  const requested = params.requestedQty;
  const sideLabel = params.side === "buy" ? "Buy" : "Sell";

  if (executedQty <= 0 && orderId) {
    return `${sideLabel} limit order placed on the book (${fmtOrderQty(requested)} ${baseAsset})`;
  }

  if (fills.length === 0 && executedQty <= 0) {
    return `${sideLabel} order accepted`;
  }

  const avg =
    fills.length > 0
      ? fills.reduce((sum, f) => sum + Number(f.price) * f.qty, 0) / executedQty
      : 0;

  const fillPart = `${fmtOrderQty(executedQty)} ${baseAsset}${avg > 0 ? ` @ $${fmtOrderPrice(avg)}` : ""}`;

  if (executedQty >= requested - 1e-9) {
    return `${sideLabel} filled · ${fillPart}`;
  }

  const resting = requested - executedQty;
  return `${sideLabel} partially filled · ${fillPart} · ${fmtOrderQty(resting)} ${baseAsset} resting on book`;
}

export function extractApiErrorMessage(error: unknown): string {
  if (
    error &&
    typeof error === "object" &&
    "response" in error &&
    error.response &&
    typeof error.response === "object" &&
    "data" in error.response &&
    error.response.data &&
    typeof error.response.data === "object" &&
    "message" in error.response.data
  ) {
    return String((error.response.data as { message: string }).message);
  }
  if (error instanceof Error) return error.message;
  return "Order failed";
}
