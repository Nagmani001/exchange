import { BASE_CURRENCY } from "./consts";

/** Base assets from market seed (quote is always USDC). */
export const TOP_BASE_ASSETS = [
  "BTC",
  "ETH",
  "SOL",
  "XRP",
  "BNB",
  "DOGE",
  "ADA",
  "AVAX",
  "LINK",
  "TON",
] as const;

/** Assets users can hold balances in (quote + all traded bases). */
export const SUPPORTED_BALANCE_ASSETS = [
  BASE_CURRENCY,
  ...TOP_BASE_ASSETS,
] as const;

export type BalanceAsset = (typeof SUPPORTED_BALANCE_ASSETS)[number];

export const SIGNUP_BONUS_USDC = 5000;

export const ASSET_META: Record<
  string,
  { name: string; color: string; tag?: string }
> = {
  USDC: { name: "USD Coin", color: "bg-[#1dbf73]" },
  BTC: { name: "Bitcoin", color: "bg-[#f7931a]" },
  ETH: { name: "Ethereum", color: "bg-[#627eea]" },
  SOL: { name: "Solana", color: "bg-[#32d4c0]" },
  XRP: { name: "XRP", color: "bg-[#23292f]" },
  BNB: { name: "BNB", color: "bg-[#f3ba2f]" },
  DOGE: { name: "Dogecoin", color: "bg-[#c2a633]" },
  ADA: { name: "Cardano", color: "bg-[#0033ad]" },
  AVAX: { name: "Avalanche", color: "bg-[#e84142]" },
  LINK: { name: "Chainlink", color: "bg-[#375bd2]" },
  TON: { name: "Toncoin", color: "bg-[#0098ea]" },
};
