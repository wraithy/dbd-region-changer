export type Region = {
  pretty_name: string;
  region_code: string;
  endpoint: string;
  dualstack: string;
};

export type AppliedState = {
  region_code: string | null;
  pretty_name: string | null;
  entry_count: number;
};

export type CmdError = {
  kind: "Regions" | "Dns" | "Hosts" | "UnknownRegion";
  message: string;
};
