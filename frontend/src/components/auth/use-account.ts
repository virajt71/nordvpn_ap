import { createContext, useContext } from "react";

type Account = { username: string; signOut: () => Promise<void> };

export const AccountContext = createContext<Account | null>(null);

export function useAccount() {
  const context = useContext(AccountContext);
  if (!context) throw new Error("Account context missing");
  return context;
}
