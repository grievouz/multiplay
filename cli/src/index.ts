// Load .env into process.env first; subprocesses we spawn inherit the
// populated env. config.ts validates the CLI's own vars eagerly on import.
import "./env-loader";
import { Command } from "commander";
import { deployCommand } from "./commands/deploy";
import { devCommand } from "./commands/dev";
import { shellCommand } from "./commands/shell";

const program = new Command();

program.name("multiplay").version("0.0.0");

program.addCommand(devCommand());
program.addCommand(shellCommand());
program.addCommand(deployCommand());

void program.parseAsync(process.argv);
