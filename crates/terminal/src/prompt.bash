
case "$PS1" in
    *'\[\e]2;oterm-prompt:\a\]') ;;
    *) PS1+='\[\e]2;oterm-prompt:\a\]' ;;
esac
