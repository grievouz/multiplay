// `multiplay deploy [services...]` — SSHes to the VPS and runs
// `podman compose pull && podman compose up -d` in the stack dir.
// With no args, pulls + ups everything. With service names, scopes both.
import { spawn } from "node:child_process";
import { Command } from "commander";
import { config } from "~/config";

export function deployCommand(): Command {
  return new Command("deploy")
    .description("Pull latest images and (re)start containers on the VPS")
    .argument("[services...]", "specific services to deploy (default: all)")
    .action(async (services: string[]) => {
      const scope = services.length > 0 ? services.join(" ") : "";
      const remote = `cd ${config.stackDir} && podman compose pull ${scope} && podman compose up -d ${scope}`;
      console.error(
        `[multiplay deploy] ${config.vpsUser}@${config.vps}: ${remote}`,
      );
      const ssh = spawn("ssh", [`${config.vpsUser}@${config.vps}`, remote], {
        stdio: "inherit",
      });
      ssh.on("exit", (code, signal) => {
        if (signal) process.kill(process.pid, signal);
        else process.exit(code ?? 0);
      });
    });
}
