# The guest's bash: a small home-made powerline prompt (prompt.bash) and a
# message of the day when a terminal opens (motd.bash), for every interactive
# bash (the Bureau's terminal, the code interface's).
{ ... }:
{
  programs.bash.promptInit = builtins.readFile ./prompt.bash;
  programs.bash.interactiveShellInit = builtins.readFile ./motd.bash;
}
