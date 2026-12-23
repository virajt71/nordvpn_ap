# Shared by pre-commit and pre-push.
if ! command -v gitleaks >/dev/null 2>&1; then
    echo "Secret check failed: gitleaks is not installed (https://github.com/gitleaks/gitleaks#installing)." >&2
    exit 1
fi

# Files that must never be committed, whatever they contain.
forbidden='(^|/)(\.env(\..*)?|\.env\.credentials|credentials\.json|auth\.json|[^/]*\.(pem|key|ovpn))$|^(data|country)/'

check_names() { # reads file names on stdin
    bad=$(grep -E "$forbidden" | grep -vE '(^|/)\.env\.example$')
    if [ -n "$bad" ]; then
        echo "Secret check failed: these files must not be committed:" >&2
        echo "$bad" | sed 's/^/  /' >&2
        return 1
    fi
}
