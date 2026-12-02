# The guest's bash: a small home-made powerline prompt (prompt.bash), for
# every interactive bash.
{ ... }:
{
  programs.bash.promptInit = builtins.readFile ./prompt.bash;
}
