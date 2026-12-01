# The guest's bash prompt: a small home-made powerline (prompt.bash), for
# every interactive bash (the Bureau's terminal, the code interface's).
{ ... }:
{
  programs.bash.promptInit = builtins.readFile ./prompt.bash;
}
