import {
  CANCEL_ORDER,
  CLAIM_BALANCE,
  CREATE_ORDER,
  GET_BALANCES,
  GET_DEPTH,
  GET_OPEN_ORDERS,
  ON_RAMP,
} from "./consts";

export type BalanceEntry = {
  asset: string;
  available: string;
  locked: string;
};

export type BalancesPayload = {
  balances: BalanceEntry[];
};

export type MessageToEngine =
  | {
      type: typeof CREATE_ORDER;
      data: {
        market: string;
        price: string;
        quantity: string;
        side: "buy" | "sell";
        userId: string;
      };
    }
  | {
      type: typeof CANCEL_ORDER;
      data: {
        orderId: string;
        market: string;
      };
    }
  | {
      type: typeof ON_RAMP;
      data: {
        amount: string;
        userId: string;
        txnId: string;
      };
    }
  | {
      type: typeof GET_DEPTH;
      data: {
        market: string;
      };
    }
  | {
      type: typeof GET_OPEN_ORDERS;
      data: {
        userId: string;
        market: string;
      };
    }
  | {
      type: typeof GET_BALANCES;
      data: {
        userId: string;
      };
    }
  | {
      type: typeof CLAIM_BALANCE;
      data: {
        userId: string;
        asset: string;
        amount: string;
        txnId: string;
      };
    };

export type MessageFromEngine =
  | {
      type: "DEPTH";
      payload: {
        market: string;
        bids: [string, string][];
        asks: [string, string][];
      };
    }
  | {
      type: "ORDER_PLACED";
      payload: {
        orderId: string;
        executedQty: number;
        fills: {
          price: string;
          qty: number;
          tradeId: number;
        }[];
      };
    }
  | {
      type: "ORDER_CANCELLED";
      payload: {
        orderId: string;
        executedQty: number;
        remainingQty: number;
        error?: string;
      };
    }
  | {
      type: "OPEN_ORDERS";
      payload: {
        orderId: string;
        executedQty: number;
        price: string;
        quantity: string;
        side: "buy" | "sell";
        userId: string;
      }[];
    }
  | {
      type: "BALANCES";
      payload: BalancesPayload;
    };
